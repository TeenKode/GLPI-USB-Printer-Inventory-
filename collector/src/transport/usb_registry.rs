//! Read-only association of a present USBPRINT interface to its parent.
use std::{ffi::c_void,io,ptr::null_mut};
use super::usb_identity::{self,Association};
type Hkey=*mut c_void;
const HKLM:Hkey=0x80000002u32 as i32 as isize as Hkey;
const READ:u32=0x20019;
#[link(name="advapi32")]
extern "system"{
    fn RegOpenKeyExW(key:Hkey,sub:*const u16,options:u32,access:u32,result:*mut Hkey)->i32;
    fn RegCloseKey(key:Hkey)->i32;
    fn RegEnumKeyExW(key:Hkey,index:u32,name:*mut u16,len:*mut u32,reserved:*mut u32,class:*mut u16,class_len:*mut u32,last_write:*mut c_void)->i32;
    fn RegQueryValueExW(key:Hkey,name:*const u16,reserved:*mut u32,kind:*mut u32,data:*mut u8,len:*mut u32)->i32;
}
struct Key(Hkey);
impl Drop for Key{fn drop(&mut self){unsafe{RegCloseKey(self.0);}}}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(std::iter::once(0)).collect()}
fn check(code:i32)->io::Result<()>{if code==0{Ok(())}else{Err(io::Error::from_raw_os_error(code))}}
impl Key{
    fn open(parent:Hkey,path:&str)->io::Result<Self>{
        Self::open_view(parent,path,0)
    }
    fn open_view(parent:Hkey,path:&str,view:u32)->io::Result<Self>{
        let mut out=null_mut();
        check(unsafe{RegOpenKeyExW(parent,wide(path).as_ptr(),0,READ|view,&mut out)})?;
        Ok(Self(out))
    }
    fn child(&self,path:&str)->io::Result<Self>{Self::open(self.0,path)}
    fn names(&self)->io::Result<Vec<String>>{
        let mut out=Vec::new();
        for i in 0..4096 {
            let mut buf=[0u16;256];
            let mut len=buf.len() as u32;
            let rc=unsafe{RegEnumKeyExW(self.0,i,buf.as_mut_ptr(),&mut len,null_mut(),null_mut(),null_mut(),null_mut())};
            if rc==259{return Ok(out);}
            check(rc)?;
            if len as usize>=buf.len(){return Err(invalid("invalid registry key length"));}
            out.push(String::from_utf16(&buf[..len as usize]).map_err(|_|invalid("invalid registry key name"))?);
        }
        Err(invalid("registry enumeration limit"))
    }
    fn string(&self,name:&str)->io::Result<Option<String>>{
        let mut buf=[0u16;1024];
        let mut len=(buf.len()*2) as u32;
        let mut kind=0;
        let rc=unsafe{RegQueryValueExW(self.0,wide(name).as_ptr(),null_mut(),&mut kind,buf.as_mut_ptr().cast(),&mut len)};
        if rc==2{return Ok(None);}
        check(rc)?;
        if kind!=1 || len<2 || len%2!=0 || len as usize>buf.len()*2{return Err(invalid("unexpected registry string"));}
        let value=&buf[..len as usize/2];
        let end=value.iter().position(|c|*c==0).unwrap_or(value.len());
        if value[end..].iter().any(|c|*c!=0){return Err(invalid("invalid registry string tail"));}
        String::from_utf16(&value[..end]).map(Some).map_err(|_|invalid("invalid registry UTF-16"))
    }
}
fn invalid(message:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message.to_owned())}
pub fn associate(path:&str)->Result<Association,String>{
    associate_inner(path).map_err(|e|format!("USB identity association: {e}"))
}
fn associate_inner(path:&str)->io::Result<Association>{
    let (hardware,instance,root)=usb_identity::interface_parts(path).map_err(invalid)?;
    let usb=Key::open(HKLM,r"SYSTEM\CurrentControlSet\Enum\USB")?;
    let interface=usb.child(&format!(r"{hardware}\{instance}"))?;
    let container=interface.string("ContainerID")?.ok_or_else(||invalid("missing interface ContainerID"))?;
    let prefix=interface.string("ParentIdPrefix")?.filter(|s|!s.is_empty());
    let parent=usb.child(root)?;
    let mut parents=Vec::new();
    for name in parent.names()?{
        let key=parent.child(&name)?;
        if let Some(c)=key.string("ContainerID")?{parents.push((name,c));}
    }
    let usbprint=Key::open(HKLM,r"SYSTEM\CurrentControlSet\Enum\USBPRINT")?;
    let mut ports=Vec::new();
    let mut count=0;
    for model in usbprint.names()?{
        let model=usbprint.child(&model)?;
        for name in model.names()?{
            count+=1;
            if count>4096{return Err(invalid("USBPRINT enumeration limit"));}
            let key=model.child(&name)?;
            let Some(c)=key.string("ContainerID")? else{continue};
            if !c.eq_ignore_ascii_case(&container){continue;}
            let params=match key.child("Device Parameters"){
                Ok(k)=>k,
                Err(e) if e.raw_os_error()==Some(2)=>continue,
                Err(e)=>return Err(e),
            };
            if let Some(port)=params.string("PortName")?{ports.push((name,c,port));}
        }
    }
    usb_identity::select(&container,&parents,&ports,prefix.as_deref()).map_err(invalid)
}


/// Stock Windows GLPI Agent uses HKLM SOFTWARE\GLPI-Agent. Read both
/// WOW64 views without invoking reg.exe or interpreting localized output.
/// Refuse custom authentication, proxy and TLS settings in this pilot
/// instead of silently ignoring them or exposing secret values in logs.
pub fn agent_server_values()->Result<Vec<String>,String>{
    let mut values=Vec::new();
    for view in [0x0200,0x0100] {
        let key=match Key::open_view(HKLM,r"SOFTWARE\GLPI-Agent",view){
            Ok(key)=>key,
            Err(e) if e.raw_os_error()==Some(2)=>continue,
            Err(e)=>return Err(format!("cannot read GLPI Agent registry view: {e}")),
        };
        let Some(server)=key.string("server").map_err(|_|"invalid GLPI Agent server registry value")? else{continue};
        if server.trim().is_empty(){continue;}
        for name in ["user","password","proxy","oauth-client-id","oauth-client-secret","ca-cert-dir","ca-cert-file","ssl-cert-file","ssl-key-file","ssl-fingerprint","ssl-keystore"] {
            // Any nonempty custom setting requires a separately validated
            // inheritance implementation. Never include its value in errors.
            if key.string(name).map_err(|_|"unsupported GLPI Agent connection setting")?.map_or(false,|s|!s.trim().is_empty()){
                return Err(format!("custom GLPI Agent connection setting unsupported: {name}"));
            }
        }
        values.push(server);
    }
    Ok(values)
}
