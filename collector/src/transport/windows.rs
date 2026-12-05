//! Windows USBPRINT transport. Synchronous device I/O is isolated in a
//! supervised child process; never run the hardware worker as a service.
use std::{ffi::OsStr,fs::{File,OpenOptions},io,os::windows::fs::OpenOptionsExt};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::ffi::OsString;
use super::usbprint::{is_epson_08d1, split_multisz};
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
pub fn list_usbprint()->io::Result<Vec<OsString>> {
    // CM_GET_DEVICE_INTERFACE_LIST_PRESENT = 0; CR_BUFFER_SMALL = 0x1a.
    for _ in 0..4 {
        let mut length=0;
        let rc=unsafe{CM_Get_Device_Interface_List_SizeW(&mut length,&USBPRINT,std::ptr::null(),0)};
        if rc!=0 {return Err(io::Error::new(io::ErrorKind::Other,format!("CM size CR=0x{rc:x}")));}
        if length==0 || length>1_048_576 {return Err(io::Error::new(io::ErrorKind::InvalidData,"bad USB interface list length"));}
        let mut buffer=vec![0u16;length as usize];
        let rc=unsafe{CM_Get_Device_Interface_ListW(&USBPRINT,std::ptr::null(),buffer.as_mut_ptr(),length,0)};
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
pub fn open_l364(path:&OsStr)->io::Result<File>{
    let requested=path.to_string_lossy();
    if !is_epson_08d1(&requested) || path.encode_wide().any(|c|c==0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"unsupported USBPRINT device path"));
    }
    let actual=list_usbprint()?.into_iter().find(|p|p.to_string_lossy().eq_ignore_ascii_case(&requested))
        .ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"device is not present"))?;
    require_idle()?;
    OpenOptions::new().read(true).write(true).share_mode(0).open(actual)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usbprint_guid_matches_documented_interface() {
        let g=USBPRINT;
        let actual=format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            g.a,g.b,g.c,g.d[0],g.d[1],g.d[2],g.d[3],g.d[4],g.d[5],g.d[6],g.d[7]);
        assert_eq!(format!("#{{{actual}}}"),super::super::usbprint::USBPRINT_SUFFIX);
        assert_eq!(std::mem::size_of::<Guid>(),16);
    }
}
