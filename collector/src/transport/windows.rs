//! Windows USBPRINT transport. Synchronous device I/O is isolated in a
//! supervised child process; never run the hardware worker as a service.
use std::{ffi::OsStr,fs::{File,OpenOptions},io,os::windows::fs::OpenOptionsExt};
use std::os::windows::ffi::OsStrExt;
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
pub fn open_l364(path:&OsStr)->io::Result<File>{
    let s=path.to_string_lossy().to_ascii_lowercase();
    if !s.starts_with(r"\\?\usb#vid_04b8&pid_08d1&mi_01#") ||
       !s.ends_with("#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}") ||
       path.encode_wide().any(|c|c==0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"unsupported USBPRINT device path"));
    }
    require_idle()?;
    OpenOptions::new().read(true).write(true).share_mode(0).open(path)
}
