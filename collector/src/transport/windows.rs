//! Windows USBPRINT transport. Device I/O is isolated in a
//! supervised child process; never run the hardware worker as a service.
use std::{ffi::OsStr,fs::File,io::{self,Read,Write}};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::ffi::OsString;
use super::usbprint::{is_epson_08d1, is_epson_usbprint, epson_d4_identity, parse_epson_identity, split_multisz};
use std::ffi::c_void;
use std::ptr::null_mut;

#[repr(C)]
struct PrinterInfo2 {
    pointers: [*mut c_void;13],
    attributes:u32, priority:u32, default_priority:u32,
    start_time:u32, until_time:u32, status:u32, jobs:u32, average_ppm:u32,
}
#[link(name="winspool")]
extern "system" {
    fn EnumPrintersW(flags:u32,name:*mut u16,level:u32,buffer:*mut u8,size:u32,needed:*mut u32,returned:*mut u32)->i32;
}
pub fn require_idle() -> io::Result<()> {
    let (mut needed,mut returned)=(0u32,0u32);
    let ok=unsafe{EnumPrintersW(2,null_mut(),2,null_mut(),0,&mut needed,&mut returned)};
    if ok!=0 && needed==0 {return Ok(());}
    if ok==0 && io::Error::last_os_error().raw_os_error()!=Some(122) {return Err(io::Error::last_os_error());}
    if needed==0 || needed>16*1024*1024 {return Err(io::Error::new(io::ErrorKind::InvalidData,"bad spooler buffer length"));}
    let word=std::mem::size_of::<usize>();
    let mut data=vec![0usize;(needed as usize+word-1)/word];
    let size=(data.len()*word) as u32;
    if unsafe{EnumPrintersW(2,null_mut(),2,data.as_mut_ptr().cast(),size,&mut needed,&mut returned)}==0 {
        return Err(io::Error::last_os_error());
    }
    if returned as usize>data.len()*word/std::mem::size_of::<PrinterInfo2>() {
        return Err(io::Error::new(io::ErrorKind::InvalidData,"bad spooler record count"));
    }
    let printers=unsafe{std::slice::from_raw_parts(data.as_ptr().cast::<PrinterInfo2>(),returned as usize)};
    if printers.iter().any(|p|p.jobs!=0) {return Err(io::Error::new(io::ErrorKind::Other,"print queue not empty"));}
    Ok(())
}
#[repr(C)]
struct Guid { a:u32,b:u16,c:u16,d:[u8;8] }
const USBPRINT: Guid=Guid{a:0x28d78fad,b:0x5a12,c:0x11d1,d:[0xae,0x5b,0,0,0xf8,0x03,0xa8,0xc2]};
#[link(name="cfgmgr32")]
extern "system" {
    fn CM_Get_Device_Interface_List_SizeW(length:*mut u32,guid:*const Guid,device:*const u16,flags:u32)->u32;
    fn CM_Get_Device_Interface_ListW(guid:*const Guid,device:*const u16,buffer:*mut u16,length:u32,flags:u32)->u32;
}
pub fn list_usbprint()->io::Result<Vec<OsString>> { list_interfaces(&USBPRINT) }
fn list_interfaces(guid:&Guid)->io::Result<Vec<OsString>> {
    // CM_GET_DEVICE_INTERFACE_LIST_PRESENT = 0; CR_BUFFER_SMALL = 0x1a.
    for _ in 0..4 {
        let mut length=0;
        let rc=unsafe{CM_Get_Device_Interface_List_SizeW(&mut length,guid,std::ptr::null(),0)};
        if rc!=0 {return Err(io::Error::new(io::ErrorKind::Other,format!("CM size CR=0x{rc:x}")));}
        if length==0 || length>1_048_576 {return Err(io::Error::new(io::ErrorKind::InvalidData,"bad USB interface list length"));}
        let mut buffer=vec![0u16;length as usize];
        let rc=unsafe{CM_Get_Device_Interface_ListW(guid,std::ptr::null(),buffer.as_mut_ptr(),length,0)};
        if rc==0x1a {continue;}
        if rc!=0 {return Err(io::Error::new(io::ErrorKind::Other,format!("CM list CR=0x{rc:x}")));}
        let paths=split_multisz(&buffer).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e))?;
        let mut result:Vec<OsString>=paths.into_iter().map(OsString::from_wide).collect();
        result.sort_by_key(|p|p.to_string_lossy().to_ascii_lowercase());
        result.dedup_by(|a,b|a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()));
        return Ok(result);
    }
    Err(io::Error::new(io::ErrorKind::Other,"USB interface list changed repeatedly"))
}
/// Enumeration only. Never open scanner or vendor interfaces from this command.
pub fn list_epson_interfaces()->io::Result<()> {
    use super::usbprint::is_epson_interface;
    let classes=[
        ("USBPRINT", USBPRINT, super::usbprint::USBPRINT_SUFFIX),
        ("IMAGE", Guid{a:0x6bdd1fc6,b:0x810f,c:0x11d0,d:[0xbe,0xc7,0x08,0x00,0x2b,0xe2,0x09,0x2f]}, "#{6bdd1fc6-810f-11d0-bec7-08002be2092f}"),
        ("USB_DEVICE", Guid{a:0xa5cd7fef,b:0x35b7,c:0x11d0,d:[0xb4,0x20,0,0xc0,0x4f,0x79,0xaa,0xf1]}, "#{a5cd7fef-35b7-11d0-b420-00c04f79aaf1}"),
        ("WINUSB", Guid{a:0xdee0c8d9,b:0xba4e,c:0x46c5,d:[0x9a,0x2a,0x7d,0x35,0x9e,0x80,0xb4,0xeb]}, "#{dee0c8d9-ba4e-46c5-9a2a-7d359e80b4eb}"),
    ];
    let mut failed=false;
    for (name,guid,suffix) in classes {
        match list_interfaces(&guid) {
            Ok(paths)=>{
                let paths:Vec<_>=paths.iter().filter(|p|is_epson_interface(&p.to_string_lossy(),suffix)).collect();
                println!("CLASS={name} EPSON_INTERFACES={}",paths.len());
                for p in paths {println!("CLASS={name} PATH={} DISCOVERY_ONLY=true",p.to_string_lossy());}
            }
            Err(e)=>{failed=true;println!("CLASS={name} ERROR={e}");}
        }
    }
    if failed{Err(io::Error::new(io::ErrorKind::Other,"one or more interface classes unavailable"))}else{Ok(())}
}
#[repr(C)]
struct Overlapped {
    internal:usize, internal_high:usize,
    offset:u32, offset_high:u32, event:*mut c_void,
}
struct Event(*mut c_void);
impl Drop for Event {
    fn drop(&mut self){unsafe{CloseHandle(self.0);}}
}
#[link(name="kernel32")]
extern "system" {
    fn CreateEventW(attributes:*mut c_void,manual:i32,initial:i32,name:*const u16)->*mut c_void;
    fn CloseHandle(handle:*mut c_void)->i32;
    fn WaitForSingleObject(handle:*mut c_void,ms:u32)->u32;
    fn CancelIoEx(handle:*mut c_void,overlapped:*mut Overlapped)->i32;
    fn GetOverlappedResult(handle:*mut c_void,overlapped:*mut Overlapped,done:*mut u32,wait:i32)->i32;
    fn CreateFileW(name:*const u16,access:u32,share:u32,security:*mut c_void,creation:u32,flags:u32,template:*mut c_void)->*mut c_void;
    fn DeviceIoControl(handle:*mut c_void,code:u32,input:*mut c_void,input_len:u32,output:*mut u8,output_len:u32,done:*mut u32,overlapped:*mut c_void)->i32;
    fn ReadFile(handle:*mut c_void,buffer:*mut u8,len:u32,done:*mut u32,overlapped:*mut c_void)->i32;
    fn WriteFile(handle:*mut c_void,buffer:*const u8,len:u32,done:*mut u32,overlapped:*mut c_void)->i32;
}
pub struct UsbPrint { handle:File, trace_left:u8, overlapped:bool }

// Protocol-independent I/O completion. The caller's buffer and OVERLAPPED
// remain alive until the kernel confirms completion, including cancellation.
// If the driver cannot cancel, the existing worker watchdog is the last resort.
fn async_io(handle:*mut c_void, timeout:u32, read:bool,
    start:impl FnOnce(*mut c_void,*mut u32,*mut c_void)->i32)->io::Result<u32> {
    let raw_event=unsafe{CreateEventW(null_mut(),1,0,std::ptr::null())};
    if raw_event.is_null(){return Err(io::Error::last_os_error());}
    let event=Event(raw_event);
    let mut ov=Overlapped{internal:0,internal_high:0,offset:0,offset_high:0,event:event.0};
    let mut done=0u32;
    // Non-null byte count also accommodates Windows 7 ReadFile.
    let ok=start(handle,&mut done,(&mut ov as *mut Overlapped).cast());
    if ok!=0 {
        // Query the kernel completion count even for immediate success.
        if unsafe{GetOverlappedResult(handle,&mut ov,&mut done,1)}!=0{return Ok(done);}
        return Err(io::Error::last_os_error());
    }
    let err=io::Error::last_os_error();
    if err.raw_os_error()!=Some(997){return Err(err);}
    let wait=unsafe{WaitForSingleObject(event.0,timeout)};
    let wait_error=if wait!=0 && wait!=258 {Some(io::Error::last_os_error())}else{None};
    if wait!=0 {
        // Cancel only this operation. ERROR_NOT_FOUND can mean completion raced
        // the cancellation; always obtain the final result before returning.
        unsafe{CancelIoEx(handle,&mut ov);}
    }
    let ok=unsafe{GetOverlappedResult(handle,&mut ov,&mut done,1)};
    if let Some(err)=wait_error{return Err(err);}
    if ok!=0 {return Ok(done);}
    let err=io::Error::last_os_error();
    if wait==258 && err.raw_os_error()==Some(995){
        if read {return Ok(0);}
        return Err(io::Error::new(io::ErrorKind::TimedOut,"USB write canceled after timeout"));
    }
    Err(err)
}
impl UsbPrint {
    fn trace(&mut self, direction:&str, bytes:&[u8], requested:usize){
        if self.trace_left==0 {return;}
        self.trace_left-=1;
        let hex=bytes.iter().take(64).map(|b|format!("{b:02X}")).collect::<Vec<_>>().join("-");
        println!("{direction} bytes={} requested={requested} HEX={hex}{}",bytes.len(),if bytes.len()>64{"..."}else{""});
    }
}
impl Read for UsbPrint {
    fn read(&mut self,buf:&mut[u8])->io::Result<usize>{
        let n=u32::try_from(buf.len()).map_err(|_|io::Error::new(io::ErrorKind::InvalidInput,"read too large"))?;
        let mut done=0;
        if self.overlapped {
            done=async_io(self.handle.as_raw_handle(),500,true,|h,d,o|unsafe{ReadFile(h,buf.as_mut_ptr(),n,d,o)})?;
        } else {
            let ok=unsafe{ReadFile(self.handle.as_raw_handle(),buf.as_mut_ptr(),n,&mut done,null_mut())};
            if ok==0 {return Err(io::Error::last_os_error());}
        }
        if done>n {return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid ReadFile count"));}
        self.trace("RX",&buf[..done as usize],buf.len());
        Ok(done as usize)
    }
}
impl Write for UsbPrint {
    fn write(&mut self,buf:&[u8])->io::Result<usize>{
        let n=u32::try_from(buf.len()).map_err(|_|io::Error::new(io::ErrorKind::InvalidInput,"write too large"))?;
        let mut done=0;
        if self.overlapped {
            done=async_io(self.handle.as_raw_handle(),1500,false,|h,d,o|unsafe{WriteFile(h,buf.as_ptr(),n,d,o)})?;
        } else {
            let ok=unsafe{WriteFile(self.handle.as_raw_handle(),buf.as_ptr(),n,&mut done,null_mut())};
            if ok==0 {return Err(io::Error::last_os_error());}
        }
        if done>n {return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid WriteFile count"));}
        self.trace("TX",&buf[..done as usize],buf.len());
        Ok(done as usize)
    }
    fn flush(&mut self)->io::Result<()> {Ok(())}
}
fn open_printer_handle(path:&OsStr,overlapped:bool)->io::Result<UsbPrint>{
    let requested=path.to_string_lossy();
    if !super::usbprint::is_usbprint_path(&requested) || path.encode_wide().any(|c|c==0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"unsupported USBPRINT device path"));
    }
    let actual=list_usbprint()?.into_iter().find(|p|p.to_string_lossy().eq_ignore_ascii_case(&requested))
        .ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"device is not present"))?;
    require_idle()?;
    println!("QUEUE_IDLE=OK");
    let wide:Vec<u16>=actual.encode_wide().chain(std::iter::once(0)).collect();
    // Exactly the same open flags as the successful C# hardware prototype.
    let flags=if overlapped{0x40000000}else{0};
    let h=unsafe{CreateFileW(wide.as_ptr(),0xc0000000,0,null_mut(),3,flags,null_mut())};
    if h as isize == -1 {return Err(io::Error::last_os_error());}
    let handle=unsafe{File::from_raw_handle(h)};
    println!("OPEN=OK API=CreateFileW/ReadFile/WriteFile MODE={}",if overlapped{"OVERLAPPED"}else{"SYNC"});
    Ok(UsbPrint{handle,trace_left:96,overlapped})
}
fn open_epson_handle(path:&OsStr,overlapped:bool)->io::Result<UsbPrint>{
    if !is_epson_usbprint(&path.to_string_lossy()){
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"not an Epson USBPRINT interface"));
    }
    open_printer_handle(path,overlapped)
}
fn read_identity(io:&UsbPrint)->io::Result<Vec<u8>> {
    // Microsoft documents a 4094 byte limit for certain USBPRINT devices.
    let mut buffer=vec![0u8;4094];
    let mut done=0u32;
    if io.overlapped {
        done=async_io(io.handle.as_raw_handle(),1500,false,|h,d,o|unsafe{DeviceIoControl(h,0x220034,null_mut(),0,buffer.as_mut_ptr(),buffer.len() as u32,d,o)})?;
    } else {
        let ok=unsafe{DeviceIoControl(io.handle.as_raw_handle(),0x220034,null_mut(),0,buffer.as_mut_ptr(),buffer.len() as u32,&mut done,null_mut())};
        if ok==0 {return Err(io::Error::new(io::ErrorKind::Other,format!("IEEE1284 identity query: {}",io::Error::last_os_error())));}
    }
    if done as usize>buffer.len(){return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid IEEE1284 byte count"));}
    buffer.truncate(done as usize);
    Ok(buffer)
}
pub fn identify_epson(path:&OsStr)->io::Result<()> {
    let io=open_epson_handle(path,false)?;
    let raw=read_identity(&io)?;
    let id=parse_epson_identity(&raw).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e))?;
    println!("MODEL={}\nCOMMAND_SET={}\nPROTOCOL={}",id.model,id.commands,id.protocol());
    Ok(())
}
pub fn open_epson(path:&OsStr)->io::Result<UsbPrint>{
    let io=open_epson_handle(path,false)?;
    if !is_epson_08d1(&path.to_string_lossy()) {
        let raw=read_identity(&io)?;
        let id=epson_d4_identity(&raw).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e))?;
        println!("MODEL={}\nCOMMAND_SET={}\nPROTOCOL={}",id.model,id.commands,id.protocol());
    }
    Ok(io)
}

pub fn open_epson_overlapped(path:&OsStr)->io::Result<UsbPrint>{
    // Explicit experimental mode, only for the hardware family already probed
    // physically. No automatic switch or driver change.
    if !is_epson_08d1(&path.to_string_lossy()){
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"overlapped probe requires validated 08D1 interface"));
    }
    open_epson_handle(path,true)
}

pub fn identify_printer(path:&OsStr)->io::Result<()> {
    let io=open_printer_handle(path,true)?;
    let raw=read_identity(&io)?;
    let id=super::usbprint::parse_printer_identity(&raw).map_err(|e|io::Error::new(io::ErrorKind::InvalidData,e))?;
    println!("MANUFACTURER={}\nMODEL={}\nCOMMAND_SET={}\nPJL_ADVERTISED={}",id.manufacturer,id.model,id.commands,id.has("PJL"));
    Ok(())
}
pub fn probe_pjl(path:&OsStr)->Result<(),String>{
    let io=open_printer_handle(path,true).map_err(|e|e.to_string())?;
    let raw=read_identity(&io).map_err(|e|e.to_string())?;
    let id=super::usbprint::parse_printer_identity(&raw).map_err(str::to_owned)?;
    if !id.has("PJL"){return Err("PJL not explicitly advertised; no query sent".into());}
    println!("MANUFACTURER={}\nMODEL={}\nCOMMAND_SET={}",id.manufacturer,id.model,id.commands);
    // Explicit operator-selected diagnostic only. No generic model allowlist,
    // no automatic publishing, no retry on a failed exchange.
    require_idle().map_err(|e|e.to_string())?;
    let token=format!("USBPI-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos());
    let pages=crate::providers::pjl::collect(io,&token)?;
    println!("PJL_ENGINE_PAGECOUNT={pages}\nSEMANTICS_VERIFIED=false\nGLPI_EXPORT=DISABLED");
    Ok(())
}

pub fn probe_vendor(path:&OsStr)->Result<(),String>{
    use crate::providers::vendor_pjl;
    let mut io=open_printer_handle(path,true).map_err(|e|e.to_string())?;
    let raw=read_identity(&io).map_err(|e|e.to_string())?;
    let id=super::usbprint::parse_printer_identity(&raw).map_err(str::to_owned)?;
    let queries=vendor_pjl::queries(id.manufacturer);
    if queries.is_empty()||!id.has("PJL"){return Err("no applicable advertised vendor PJL capability; nothing sent".into());}
    println!("MANUFACTURER={}\nMODEL={}\nCOMMAND_SET={}",id.manufacturer,id.model,id.commands);
    let nonce=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    for (i,&query) in queries.iter().enumerate(){
        require_idle().map_err(|e|e.to_string())?;
        let token=format!("USBPI-{}-{nonce}-{i}",std::process::id());
        println!("QUERY={}",query.name());
        let reply=vendor_pjl::exchange(&mut io,query,&token)?;
        let hex=reply.iter().map(|b|format!("{b:02X}")).collect::<Vec<_>>().join("");
        println!("VENDOR_REPLY_HEX={hex}");
        match vendor_pjl::named_counters(&reply){
            Ok(values)=>for (key,value) in values{println!("CANDIDATE_{key}={value}");},
            Err(e)=>println!("COUNTER_PARSE_UNAVAILABLE={e}"),
        }
    }
    println!("SEMANTICS_VERIFIED=false\nGLPI_EXPORT=DISABLED");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapped_io_file_smoke(){
        use std::os::windows::fs::OpenOptionsExt;
        let path=std::env::temp_dir().join(format!("usb-printer-overlapped-{}-{}.tmp",
            std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let file=std::fs::OpenOptions::new().read(true).write(true).create_new(true)
            .custom_flags(0x40000000).open(&path).unwrap();
        let handle=file.as_raw_handle();
        let bytes=b"test";
        let written=async_io(handle,1500,false,|h,d,o|unsafe{WriteFile(h,bytes.as_ptr(),bytes.len() as u32,d,o)});
        let mut buf=[0u8;4];
        let read=async_io(handle,1500,true,|h,d,o|unsafe{ReadFile(h,buf.as_mut_ptr(),buf.len() as u32,d,o)});
        drop(file);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(written.unwrap(),4);
        assert_eq!(read.unwrap(),4);
        assert_eq!(&buf,bytes);
    }
    #[test]
    fn overlapped_abi_layout(){
        let size=std::mem::size_of::<usize>();
        assert_eq!(std::mem::size_of::<Overlapped>(),3*size+8);
        assert_eq!(std::mem::align_of::<Overlapped>(),size);
    }
    #[test]
    fn usbprint_guid_matches_documented_interface() {
        let g=USBPRINT;
        let actual=format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            g.a,g.b,g.c,g.d[0],g.d[1],g.d[2],g.d[3],g.d[4],g.d[5],g.d[6],g.d[7]);
        assert_eq!(format!("#{{{actual}}}"),super::super::usbprint::USBPRINT_SUFFIX);
        assert_eq!(std::mem::size_of::<Guid>(),16);
    }
}
