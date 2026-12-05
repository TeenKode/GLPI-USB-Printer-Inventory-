use usb_printer_collector::providers::epson::st2::{self,EpsonStatus};
use usb_printer_collector::inventory;
fn timestamp()->u64{std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d|d.as_secs()).unwrap_or(0)}
#[cfg(windows)]
fn hostname()->String{std::env::var("COMPUTERNAME").unwrap_or_default()}

fn print_status(status:EpsonStatus) {
    if let Some((total,color,mono))=st2::candidate_impressions(&status){println!("CANDIDATE_TOTAL={total}\nCANDIDATE_COLOR={color}\nCANDIDATE_MONO={mono}");}
    if let Some(serial)=status.serial { println!("SERIAL={serial}"); }
    for (i,value) in status.paper_slots.iter().enumerate() {
        println!("PAPER_SLOT_{i}={}",value.map(|v|v.to_string()).unwrap_or_else(||"UNAVAILABLE".into()));
    }
    println!("SEMANTICS_VERIFIED=false");
    println!("GLPI_EXPORT=DISABLED");
}
#[cfg(windows)]
fn supervised(path:&std::ffi::OsStr, structured:bool)->Result<String,String>{
    supervised_mode(path,if structured {"--internal-epson-json-worker"} else {"--internal-epson-worker"})
}
#[cfg(windows)]
fn supervised_mode(path:&std::ffi::OsStr, mode:&str)->Result<String,String>{
    use std::{process::{Command,Stdio},time::{Instant,Duration},io::Read};
    let mut child=Command::new(std::env::current_exe().map_err(|e|e.to_string())?)
        .arg(mode).arg(path).stdin(Stdio::null())
        .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;
    let out=child.stdout.take().ok_or("worker stdout missing")?;
    let reader=std::thread::spawn(move || {
        let mut report=String::new();
        out.take(524288).read_to_string(&mut report).map(|_|report)
    });
    let start=Instant::now();
    loop {
        match child.try_wait(){
            Ok(Some(status))=>{
                let report=reader.join().map_err(|_|"worker output reader panicked")?.map_err(|e|e.to_string())?;
                if status.success(){return Ok(report);}
                return Err(format!("{report}worker failed: {status}"));
            }
            Ok(None) if start.elapsed()<Duration::from_secs(25)=>std::thread::sleep(Duration::from_millis(50)),
            Ok(None)=>{
                child.kill().map_err(|e|format!("watchdog termination failed: {e}"))?;
                let deadline=Instant::now()+Duration::from_secs(3);
                loop {
                    if child.try_wait().map_err(|e|e.to_string())?.is_some() {
                        let report=reader.join().ok().and_then(Result::ok).unwrap_or_default();
                        return Err(format!("{report}watchdog timeout; USB worker terminated; check normal printing"));
                    }
                    if Instant::now()>=deadline {return Err("watchdog timeout; USB worker termination not confirmed".into());}
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            Err(e)=>{let _=child.kill();return Err(e.to_string());}
        }
    }
}
#[cfg(windows)]
fn discover(probe:bool, overlapped:bool)->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::{is_epson_08d1,is_epson_usbprint}};
    use std::fmt::Write;
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    let supported:Vec<_>=paths.iter().filter(|p|is_epson_08d1(&p.to_string_lossy())).collect();
    let all_epson=paths.iter().filter(|p|is_epson_usbprint(&p.to_string_lossy())).count();
    let mut report=format!("USBPRINT_INTERFACES={}\nEPSON_INTERFACES={}\nEPSON_08D1_INTERFACES={}\n",paths.len(),all_epson,supported.len());
    for p in &paths {
        writeln!(report,"PATH={} PROFILE={}",p.to_string_lossy(),if is_epson_08d1(&p.to_string_lossy()){"EPSON_08D1_EXPERIMENTAL"}else if is_epson_usbprint(&p.to_string_lossy()){"EPSON_DISCOVERED_MANUAL_PROBE_REQUIRED"}else{"UNSUPPORTED"}).unwrap();
    }
    if !probe {print!("{report}");return Ok(());}
    if supported.len()>16 {return Err("too many matching interfaces; use manual probe".into());}
    let mut errors=0usize;
    let mut attempted=0usize;
    for path in supported {
        attempted+=1;
        writeln!(report,"=== DEVICE {attempted}: {} ===",path.to_string_lossy()).unwrap();
        match if overlapped {supervised_mode(path,"--internal-epson-overlapped-worker")} else {supervised(path,false)} {
            Ok(output)=>report.push_str(&output),
            Err(e)=>{
                errors+=1;
                writeln!(report,"ERROR={e}").unwrap();
                // Avoid continuing after a failed session that may leave a device in D4 mode.
                break;
            }
        }
    }
    writeln!(report,"ATTEMPTED={attempted} ERRORS={errors}\n=== DONE ===").unwrap();
    print!("{report}");
    if errors==0 {Ok(())} else {Err("one or more probes failed; stopped further device access".into())}
}
#[cfg(windows)]
fn identify_all_epson()->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_epson_usbprint};
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    let paths:Vec<_>=paths.iter().filter(|p|is_epson_usbprint(&p.to_string_lossy())).collect();
    println!("EPSON_INTERFACES={}",paths.len());
    if paths.len()>16{return Err("too many Epson interfaces".into());}
    let mut errors=0;
    for (i,path) in paths.iter().enumerate(){
        println!("=== EPSON {} PATH={} ===",i+1,path.to_string_lossy());
        match supervised_mode(path,"--internal-epson-id-worker"){
            Ok(out)=>print!("{out}"),
            Err(e)=>{println!("ERROR={e}");errors+=1;break;}
        }
    }
    println!("IDENTITY_ERRORS={errors}");
    if errors==0{Ok(())}else{Err("identity query failed; stopped further USB access".into())}
}
#[cfg(windows)]
fn identify_all_printers()->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_usbprint_path};
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    let paths:Vec<_>=paths.iter().filter(|p|is_usbprint_path(&p.to_string_lossy())).collect();
    println!("USBPRINT_CANDIDATES={}",paths.len());
    if paths.len()>16{return Err("too many USBPRINT candidates; identify individually".into());}
    let mut errors=0;
    for (i,path) in paths.iter().enumerate(){
        println!("=== PRINTER {} PATH={} ===",i+1,path.to_string_lossy());
        match supervised_mode(path,"--internal-printer-id-worker"){
            Ok(out)=>print!("{out}"),
            Err(e)=>{println!("ERROR={e}");errors+=1;break;}
        }
    }
    println!("IDENTITY_ERRORS={errors}");
    if errors==0{Ok(())}else{Err("identity query failed; stopped further USB access".into())}
}
#[cfg(windows)]
fn probe_pjl_single()->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_usbprint_path};
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    if paths.len()!=1 || !is_usbprint_path(&paths[0].to_string_lossy()){
        return Err("exactly one present USBPRINT interface required; use explicit path otherwise".into());
    }
    supervised_mode(&paths[0],"--internal-pjl-worker").map(|r|print!("{r}"))
}
#[cfg(windows)]
fn probe_vendor_single()->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_usbprint_path};
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    if paths.len()!=1 || !is_usbprint_path(&paths[0].to_string_lossy()){
        return Err("exactly one present USBPRINT interface required; use explicit path otherwise".into());
    }
    supervised_mode(&paths[0],"--internal-vendor-worker").map(|r|print!("{r}"))
}
#[cfg(windows)]
fn probe_hp_ews_single()->Result<(),String>{
    let paths=usb_printer_collector::transport::windows::list_hp_winusb().map_err(|e|e.to_string())?;
    if paths.len()!=1{return Err("exactly one HP WinUSB candidate required; list or select an explicit path".into());}
    supervised_mode(&paths[0],"--internal-hp-ews-worker").map(|r|print!("{r}"))
}
#[cfg(windows)]
fn collect_json()->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_epson_08d1};
    let mut observations=Vec::new();
    let mut errors=Vec::new();
    let (mut detected,mut supported)=(0,0);
    match windows::list_usbprint(){
        Err(e)=>errors.push(format!("USB enumeration: {e}")),
        Ok(paths)=>{
            detected=paths.len();
            let candidates:Vec<_>=paths.iter().filter(|p|is_epson_08d1(&p.to_string_lossy())).collect();
            supported=candidates.len();
            if supported>16 {errors.push("too many supported interfaces".into());}
            else {
                for (i,path) in candidates.into_iter().enumerate(){
                    match supervised(path,true) {
                        Ok(output)=>{
                            // The same executable generates this record after successful D4 cleanup.
                            // Require exactly one record; never include arbitrary worker logs in JSON.
                            let mut records=output.lines().filter_map(|line|line.strip_prefix("OBSERVATION_JSON="));
                            match (records.next(),records.next()){
                                (Some(record),None) if record.starts_with('{') && record.ends_with('}')=>observations.push(record.to_owned()),
                                _=>{errors.push(format!("device {}: missing or duplicate observation",i+1));break;}
                            }
                        }
                        Err(e)=>{
                            // Keep stage-specific errors, not USB paths, raw frames or serials.
                            let detail=e.lines().filter_map(|line|line.strip_prefix("ERROR=")).last().unwrap_or_else(||if e.contains("watchdog timeout"){"watchdog timeout; check normal printing"}else{"worker failed without a stage error"});
                            let detail:String=detail.chars().take(512).collect();
                            errors.push(format!("device {}: {}",i+1,detail));break;
                        }
                    }
                }
            }
        }
    }
    println!("{}",inventory::report(&hostname(),timestamp(),"live",detected,supported,&observations,&errors));
    if errors.is_empty(){Ok(())}else{Err("collection failed; see JSON errors".into())}
}
#[cfg(windows)]
fn managed_collect_json(preview:bool)->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_usbprint_path};
    let mut observations=Vec::new();
    let mut identities=Vec::new();
    let mut errors=Vec::new();
    let mut detected=0;
    match windows::list_usbprint(){
        Err(e)=>errors.push(format!("USB enumeration: {e}")),
        Ok(paths)=>{
            detected=paths.len();
            if detected>16 {errors.push("too many USBPRINT interfaces".into());}
            else {
                for (i,path) in paths.iter().enumerate(){
                    if !is_usbprint_path(&path.to_string_lossy()){
                        errors.push(format!("device {}: unsupported USBPRINT path",i+1));break;
                    }
                    match supervised_mode(path,if preview{"--internal-managed-preview-worker"}else{"--internal-managed-worker"}){
                        Ok(output)=>{
                            let mut records=output.lines().filter_map(|line|line.strip_prefix("OBSERVATION_JSON="));
                            let skipped=output.lines().filter(|line|*line=="MANAGED_SKIP=IDENTITY_ONLY").count();
                            let mut ids=output.lines().filter_map(|line|line.strip_prefix("IDENTITY_JSON="));
                            match (records.next(),records.next(),skipped,ids.next(),ids.next()){
                                (Some(record),None,0,None,None) if record.starts_with('{')&&record.ends_with('}')=>observations.push(record.to_owned()),
                                (None,None,1,Some(id),None) if id.starts_with('{')&&id.ends_with('}')=>identities.push(id.to_owned()),
                                _=>{errors.push(format!("device {}: invalid worker result",i+1));break;}
                            }
                        }
                        Err(e)=>{
                            let detail=e.lines().filter_map(|line|line.strip_prefix("ERROR=")).last().unwrap_or_else(||if e.contains("watchdog timeout"){"watchdog timeout; check normal printing"}else{"worker failed"});
                            errors.push(format!("device {}: {}",i+1,detail.chars().take(512).collect::<String>()));break;
                        }
                    }
                }
            }
        }
    }
    println!("{}",inventory::managed_report(&hostname(),timestamp(),if preview{"glpi_native_preview"}else{"glpi_managed_dry_run"},detected,&observations,&identities,&errors));
    if errors.is_empty(){Ok(())}else{Err("managed collection failed; see JSON errors".into())}
}
#[cfg(windows)]
fn inject_glpi(url:&str)->Result<(),String>{
    use usb_printer_collector::{pilot,transport::{windows,usbprint::is_usbprint_path}};
    pilot::validate_url(url)?;
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    // Pilot: do not partially submit a multi-device or ambiguous host.
    if paths.len()!=1 || !is_usbprint_path(&paths[0].to_string_lossy()){
        return Err("experimental native import requires exactly one present USBPRINT interface".into());
    }
    let result=supervised_mode(&paths[0],"--internal-native-inject-worker")?;
    let mut bodies=result.lines().filter_map(|l|l.strip_prefix("INVENTORY_JSON="));
    let mut ids=result.lines().filter_map(|l|l.strip_prefix("INJECTOR_UUID="));
    match (bodies.next(),bodies.next(),ids.next(),ids.next()){
        (Some(body),None,Some(id),None) if body.starts_with('{')&&body.ends_with('}')=>pilot::submit(url,id,body),
        _=>Err("invalid or missing native worker payload; nothing sent".into())
    }
}
fn main(){
    let mut args=std::env::args_os().skip(1);
    let result=match (args.next(),args.next(),args.next()){
        (Some(a),None,None) if a=="--version"=>{println!("{}",env!("CARGO_PKG_VERSION"));Ok(())}
        (Some(a),Some(path),None) if a=="--parse-ledm"=>{
            std::fs::read_to_string(path).map_err(|e|e.to_string()).and_then(|xml|usb_printer_collector::providers::ledm::parse_usage(&xml)).map(|usage|println!("{usage:?}\nSEMANTICS_VERIFIED=false\nGLPI_EXPORT=DISABLED"))
        }
        (Some(a),Some(path),None) if a=="--parse-st2"=>{
            std::fs::read(path).map_err(|e|e.to_string()).and_then(|b|st2::parse_st2(&b).map_err(str::to_owned)).map(print_status)
        }
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--probe-epson"=>supervised(&path,false).map(|r|print!("{r}")),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--list-usb"=>discover(false,false),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--probe-auto"=>discover(true,false),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--probe-overlapped-auto"=>discover(true,true),
        (Some(a),Some(path),None) if a=="--parse-st2-json"=>{
            match std::fs::read(path).map_err(|e|e.to_string()).and_then(|b|st2::parse_st2(&b).map_err(str::to_owned)){
                Ok(status)=>{println!("{}",inventory::report("",timestamp(),"offline_fixture",0,0,&[inventory::epson_observation(&status)],&[]));Ok(())}
                Err(e)=>{println!("{}",inventory::report("",timestamp(),"offline_fixture",0,0,&[],&[e.clone()]));Err(e)}
            }
        }
        (Some(a),Some(path),None) if a=="--parse-st2-preview"=>{
            std::fs::read(path).map_err(|e|e.to_string())
                .and_then(|b|st2::parse_st2(&b).map_err(str::to_owned))
                .and_then(|s|inventory::l364_native_preview(&s).map_err(str::to_owned))
                .map(|record|println!("{}",inventory::report("",timestamp(),"offline_preview_fixture",0,0,&[record],&[])))
        }
        #[cfg(windows)]
        (Some(a),None,None) if a=="--collect"=>collect_json(),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--managed-collect"=>managed_collect_json(false),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--preview-glpi"=>managed_collect_json(true),
        #[cfg(windows)]
        (Some(a),Some(url),None) if a=="--inject-glpi"=>url.to_str().ok_or("invalid URL encoding".to_owned()).and_then(inject_glpi),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-native-inject-worker"=>{
            use usb_printer_collector::{pilot,transport::{windows,usb_registry}};
            windows::managed_collect(&path).and_then(|status|{
                let status=status.ok_or("unsupported printer profile; nothing sent")?;
                let association=usb_registry::associate(&path.to_string_lossy())?;
                let body=pilot::payload(&status,&association).map_err(str::to_owned)?;
                println!("INJECTOR_UUID={}",&association.container_id[1..37]);
                println!("INVENTORY_JSON={body}");
                Ok(())
            }).map_err(|e|{println!("ERROR={e}");e})
        },
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-managed-worker" || a=="--internal-managed-preview-worker"=>{
            match usb_printer_collector::transport::windows::managed_collect(&path){
                Ok(Some(status))=>{
                    if a=="--internal-managed-preview-worker" {
                        match usb_printer_collector::transport::usb_registry::associate(&path.to_string_lossy()).and_then(|a|inventory::l364_preview_with_identity(&status,Some(&a)).map_err(str::to_owned)){
                            Ok(record)=>{println!("OBSERVATION_JSON={record}");Ok(())},
                            Err(e)=>{println!("ERROR={e}");Err(e.to_owned())}
                        }
                    } else {println!("OBSERVATION_JSON={}",inventory::epson_observation(&status));Ok(())}
                },
                Ok(None)=>{println!("MANAGED_SKIP=IDENTITY_ONLY");Ok(())},
                Err(e)=>{println!("ERROR={e}");Err(e)}
            }
        },
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--identify-printer"=>supervised_mode(&path,"--internal-printer-id-worker").map(|r|print!("{r}")),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--probe-pjl"=>supervised_mode(&path,"--internal-pjl-worker").map(|r|print!("{r}")),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--probe-pjl-single"=>probe_pjl_single(),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--probe-vendor"=>supervised_mode(&path,"--internal-vendor-worker").map(|r|print!("{r}")),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--probe-vendor-single"=>probe_vendor_single(),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--list-hp-ews"=>usb_printer_collector::transport::windows::list_hp_winusb().map(|paths|{for p in paths{println!("HP_WINUSB_CANDIDATE={}",p.to_string_lossy());}}).map_err(|e|e.to_string()),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--probe-hp-ews"=>supervised_mode(&path,"--internal-hp-ews-worker").map(|r|print!("{r}")),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--probe-hp-ews-single"=>probe_hp_ews_single(),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-hp-ews-worker"=>usb_printer_collector::transport::windows::probe_hp_ews(&path).map_err(|e|{println!("ERROR={e}");e}),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-vendor-worker"=>usb_printer_collector::transport::windows::probe_vendor(&path).map_err(|e|{println!("ERROR={e}");e}),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-printer-id-worker"=>usb_printer_collector::transport::windows::identify_printer(&path).map_err(|e|{println!("ERROR={e}");e.to_string()}),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-pjl-worker"=>usb_printer_collector::transport::windows::probe_pjl(&path).map_err(|e|{println!("ERROR={e}");e}),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--identify-epson"=>identify_all_epson(),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--identify-all-printers"=>identify_all_printers(),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--list-epson-interfaces"=>usb_printer_collector::transport::windows::list_epson_interfaces().map_err(|e|e.to_string()),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-epson-id-worker"=>usb_printer_collector::transport::windows::identify_epson(&path).map_err(|e|{println!("ERROR={e}");e.to_string()}),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-epson-worker" || a=="--internal-epson-json-worker" || a=="--internal-epson-overlapped-worker"=>{
            use usb_printer_collector::{transport::windows,providers::epson::session};
            let r=if a=="--internal-epson-json-worker" && !usb_printer_collector::transport::usbprint::is_epson_08d1(&path.to_string_lossy()) {
                Err("unvalidated hardware profile; structured collection disabled".to_owned())
            } else if a=="--internal-epson-overlapped-worker" {windows::open_epson_overlapped(&path).map_err(|e|e.to_string()).and_then(session::collect)} else {windows::open_epson(&path).map_err(|e|e.to_string()).and_then(session::collect)};
            match r {Ok(s)=>{println!("D4_EXIT=OK");if a=="--internal-epson-json-worker"{println!("OBSERVATION_JSON={}",inventory::epson_observation(&s));}else{print_status(s);}Ok(())},Err(e)=>{println!("ERROR={e}");Err(e)}}
        }
        _=>{eprintln!("Usage: usb-printer-collector --version | --parse-ledm FILE | --parse-st2 FILE | --parse-st2-json FILE | --parse-st2-preview FILE | --collect | --managed-collect | --preview-glpi | --inject-glpi URL (experimental) | --list-usb | --list-epson-interfaces | --identify-all-printers | --identify-printer USBPRINT_PATH | --probe-pjl USBPRINT_PATH | --probe-pjl-single | --probe-vendor USBPRINT_PATH | --probe-vendor-single | --list-hp-ews | --probe-hp-ews USB_PATH | --probe-hp-ews-single | --identify-epson | --probe-auto | --probe-overlapped-auto | --probe-epson USBPRINT_PATH (Windows; auto collection 08D1 only; explicit probe on other D4/BDC Epson models experimental)");std::process::exit(2);}
    };
    if let Err(e)=result{eprintln!("{e}");std::process::exit(1);}
}
