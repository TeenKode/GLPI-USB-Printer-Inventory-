//! Explicit, experimental native Injector export. No PC, serial or URL is built in.
use crate::{inventory::quote, providers::epson::st2::{EpsonStatus,candidate_impressions},transport::usb_identity::{Association,valid_container}};

pub fn validate_url(url:&str)->Result<(), &'static str>{
    let rest=url.strip_prefix("https://").or_else(||url.strip_prefix("http://")).ok_or("HTTP(S) URL required")?;
    let (host,path)=rest.split_once('/').ok_or("explicit inventory endpoint required")?;
    if host.is_empty() || url.len()>512 ||
        !host.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'-'|b':')) ||
        !path.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'/'|b'.'|b'_'|b'-')) ||
        path.split('/').any(|p|p==".."||p==".") {
        return Err("unsupported URL; no credentials, query or shell characters");
    }
    Ok(())
}

/// Resolve a single configured target, never guess among multiple servers.
/// The same registry value can appear in both WOW64 views.
pub fn configured_target(values:&[String])->Result<String,&'static str>{
    let mut targets=Vec::new();
    for value in values {
        let value=value.trim();
        if value.is_empty(){continue;}
        let value=if value.starts_with('"')&&value.ends_with('"')&&value.len()>1 ||
            value.starts_with('\'')&&value.ends_with('\'')&&value.len()>1 {
            &value[1..value.len()-1]
        }else{value};
        for target in value.split(','){
            let target=target.trim();
            if target.is_empty(){return Err("empty agent server entry");}
            let mut url=if target.contains("://"){target.to_owned()}else{format!("http://{target}")};
            if !url.split_once("://").map_or(false,|(_,rest)|rest.contains('/')){url.push('/');}
            validate_url(&url)?;
            // Ignore only a trailing slash for the identity of the Agent
            // storage directory, not for the HTTP request itself.
            if !targets.contains(&url){targets.push(url);}
        }
    }
    if targets.len()!=1{return Err("exactly one configured GLPI Agent server required");}
    Ok(targets.pop().unwrap())
}

/// GLPI Agent 1.21 Target::Server computes this per-target directory.
/// Compare to the actual Deploy workdir; refuse execution elsewhere.
pub fn target_directory(url:&str)->String{
    url.replace('/',"_").replace(':',"..").trim_end_matches('_').to_owned()
}
pub fn verify_deploy_directory(url:&str,cwd:&std::path::Path)->Result<(), &'static str>{
    let job=cwd.parent().ok_or("not running in GLPI Deploy workdir")?;
    let deploy=job.parent().ok_or("not running in GLPI Deploy workdir")?;
    let target=deploy.parent().ok_or("not running in GLPI Deploy workdir")?;
    if job.file_name().and_then(|s|s.to_str())!=Some("workdir") ||
        deploy.file_name().and_then(|s|s.to_str())!=Some("deploy") ||
        target.file_name().and_then(|s|s.to_str())!=Some(target_directory(url).as_str()){
        return Err("configured server does not match current GLPI Deploy target");
    }
    Ok(())
}
#[cfg(windows)]
pub fn resolve_agent_target()->Result<String,String>{
    let values=crate::transport::usb_registry::agent_server_values()?;
    let url=configured_target(&values)?;
    let cwd=std::env::current_dir().map_err(|e|e.to_string())?;
    verify_deploy_directory(&url,&cwd)?;
    println!("GLPI_TARGET_SOURCE=agent_registry_and_deploy_workdir");
    Ok(url)
}

pub fn payload(status:&EpsonStatus,a:&Association)->Result<String,&'static str>{
    let hardware=status.serial.as_deref().ok_or("missing hardware serial")?;
    if !(4..=64).contains(&hardware.len()) || !hardware.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_')){
        return Err("invalid hardware serial");
    }
    let serial=&a.inventory_serial;
    if !(4..=128).contains(&serial.len()) || !serial.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.')) || !valid_container(&a.container_id){
        return Err("invalid inventory identity");
    }
    let (total,color,mono)=candidate_impressions(status).ok_or("missing or overflowing counters")?;
    if total>i32::MAX as u32 {return Err("counter exceeds GLPI signed INT");}
    // No manufacturer/model overwrite, no unsupported counters, no invented IP.
    Ok(format!(r#"{{"deviceid":{},"itemtype":"Printer","partial":true,"action":"inventory","content":{{"versionclient":{},"network_device":{{"type":"Printer","name":"EPSON L364 Series","serial":{}}},"pagecounters":{{"total":{},"black":{},"color":{}}}}}}}"#,
        quote(&format!("USBPI-EPSON-L364-{serial}")),quote(concat!("USBPrinterInventory-",env!("CARGO_PKG_VERSION"))),quote(serial),total,mono,color))
}

#[cfg(windows)]
pub fn submit(url:&str,uuid:&str,body:&str)->Result<(),String>{
    use std::{path::PathBuf,process::{Command,Stdio},time::{Duration,Instant},io::Write};
    validate_url(url)?;
    if !valid_container(&format!("{{{uuid}}}")) {return Err("invalid injector file identity".into());}
    // The installed 1.21 batch wrapper calls these exact native Perl
    // components. Invoke them directly to preserve exit status, avoid cmd
    // argument reinterpretation, and use the existing Agent installation.
    let mut roots=Vec::new();
    for key in ["ProgramW6432","ProgramFiles","ProgramFiles(x86)"] {
        if let Some(dir)=std::env::var_os(key){
            let root=PathBuf::from(dir).join("GLPI-Agent");
            if root.join("glpi-injector.bat").is_file()
                && root.join("perl/bin/glpi-agent.exe").is_file()
                && root.join("perl/bin/glpi-injector").is_file(){
                let root=root.canonicalize().map_err(|e|e.to_string())?;
                if !roots.contains(&root){roots.push(root);}
            }
        }
    }
    if roots.len()!=1 {return Err("exactly one installed GLPI Injector required".into());}
    let root=&roots[0];
    let bin=root.join("perl/bin");
    let mut path=vec![bin.clone()];
    if let Some(old)=std::env::var_os("PATH"){path.extend(std::env::split_paths(&old));}
    let path=std::env::join_paths(path).map_err(|e|e.to_string())?;
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let dir=std::env::temp_dir().join(format!("usbpi-{}-{stamp}",std::process::id()));
    std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
    let _cleanup=Cleanup(dir.clone());
    let file=dir.join(format!("{uuid}.json"));
    let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e|e.to_string())?;
    f.write_all(body.as_bytes()).map_err(|e|e.to_string())?;
    drop(f);
    println!("EXPERIMENTAL_NATIVE_IMPORT=true ABSOLUTE_TOTAL_VERIFIED=false");
    println!("INVENTORY={body}");
    let mut child=Command::new(bin.join("glpi-agent.exe"))
        .arg(bin.join("glpi-injector")).arg("--file").arg(&file)
        .arg("--url").arg(url).arg("--no-compression").arg("--debug")
        .current_dir(root).env("PATH",path).stdin(Stdio::null())
        .spawn().map_err(|e|e.to_string())?;
    let start=Instant::now();
    loop {
        match child.try_wait(){
            Ok(Some(status)) if status.success()=>{
                println!("INJECTOR_EXIT=0 SERVER_ASSET_MATCH_UNVERIFIED=true");
                return Ok(());
            },
            Ok(Some(status))=>return Err(format!("Injector failed: {status}")),
            Ok(None) if start.elapsed()<Duration::from_secs(120)=>std::thread::sleep(Duration::from_millis(100)),
            Ok(None)=>{let _=child.kill();let _=child.wait();return Err("Injector timeout; server outcome unknown; no automatic retry".into());},
            Err(e)=>{let _=child.kill();let _=child.wait();return Err(e.to_string());}
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn explicit_endpoint(){
        assert!(validate_url("https://glpi.example.org/marketplace/glpiinventory/").is_ok());
        assert!(validate_url("http://192.0.2.1:8080/front/inventory.php").is_ok());
        for url in ["file:///a","https://u:p@host/a","http://host/a?secret=x","http://host/a&b","http://host/a/../b","https://host/a%22"]{
            assert!(validate_url(url).is_err(),"{url}");
        }
    }
    #[test]
    fn agent_target_resolution(){
        let url="http://glpi.example.org/marketplace/glpiinventory/";
        assert_eq!(configured_target(&[url.into(),url.into()]).unwrap(),url);
        assert_eq!(configured_target(&["'glpi.example.org/front/inventory.php'".into()]).unwrap(),"http://glpi.example.org/front/inventory.php");
        assert_eq!(configured_target(&["glpi.example.org".into()]).unwrap(),"http://glpi.example.org/");
        assert!(configured_target(&[]).is_err());
        assert!(configured_target(&[format!("{url},https://other.example.org/front/inventory.php")]).is_err());
        assert!(configured_target(&[url.into(),"https://other.example.org/front/inventory.php".into()]).is_err());
        assert!(configured_target(&["http://user:secret@glpi.example.org/".into()]).is_err());
        let p=std::path::PathBuf::from(target_directory(url)).join("deploy").join("workdir").join("job123");
        assert!(verify_deploy_directory(url,&p).is_ok());
        assert!(verify_deploy_directory("http://other.example.org/",&p).is_err());
        assert!(verify_deploy_directory(url,std::path::Path::new("arbitrary")).is_err());
    }
    #[test]
    fn dynamic_payload(){
        let mut s=EpsonStatus{paper_slots:vec![None,None,Some(22),Some(85),None,None,None,None],serial:Some("TEST1234".into()),semantics_verified:false};
        let mut a=Association{inventory_serial:"41424344".into(),container_id:"{12345678-1234-1234-1234-123456789abc}".into(),port:"USB001".into()};
        let p=payload(&s,&a).unwrap();
        assert!(p.contains(r#""serial":"41424344""#));
        assert!(p.contains(r#""pagecounters":{"total":107,"black":85,"color":22}"#));
        assert!(!p.contains("manufacturer")&&!p.contains("scanned")&&!p.contains("preview_only"));
        a.inventory_serial="OTHER1234".into();
        assert!(payload(&s,&a).unwrap().contains("OTHER1234"));
        s.paper_slots[2]=Some(i32::MAX as u32);
        assert!(payload(&s,&a).is_err());
        s.paper_slots[2]=None;
        assert!(payload(&s,&a).is_err());
    }
}
