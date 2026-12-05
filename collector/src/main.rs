use usb_printer_collector::providers::epson::st2::{self,EpsonStatus};
fn print_status(status:EpsonStatus) {
    if let Some(serial)=status.serial { println!("SERIAL={serial}"); }
    for (i,value) in status.paper_slots.iter().enumerate() {
        println!("PAPER_SLOT_{i}={}",value.map(|v|v.to_string()).unwrap_or_else(||"UNAVAILABLE".into()));
    }
    println!("SEMANTICS_VERIFIED=false");
    println!("GLPI_EXPORT=DISABLED");
}
#[cfg(windows)]
fn supervised(path:&std::ffi::OsStr)->Result<String,String>{
    use std::{process::{Command,Stdio},time::{Instant,Duration},io::Read};
    let mut child=Command::new(std::env::current_exe().map_err(|e|e.to_string())?)
        .arg("--internal-epson-worker").arg(path).stdin(Stdio::null())
        .stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;
    let out=child.stdout.take().ok_or("worker stdout missing")?;
    let reader=std::thread::spawn(move || {
        let mut report=String::new();
        out.take(16384).read_to_string(&mut report).map(|_|report)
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
fn discover(probe:bool)->Result<(),String>{
    use usb_printer_collector::transport::{windows,usbprint::is_epson_08d1};
    use std::fmt::Write;
    let paths=windows::list_usbprint().map_err(|e|e.to_string())?;
    let supported:Vec<_>=paths.iter().filter(|p|is_epson_08d1(&p.to_string_lossy())).collect();
    let mut report=format!("USBPRINT_INTERFACES={}\nEPSON_08D1_INTERFACES={}\n",paths.len(),supported.len());
    for p in &paths {
        writeln!(report,"PATH={} PROFILE={}",p.to_string_lossy(),if is_epson_08d1(&p.to_string_lossy()){"EPSON_08D1_EXPERIMENTAL"}else{"UNSUPPORTED"}).unwrap();
    }
    if !probe {print!("{report}");return Ok(());}
    if supported.len()>16 {return Err("too many matching interfaces; use manual probe".into());}
    let mut errors=0usize;
    let mut attempted=0usize;
    for path in supported {
        attempted+=1;
        writeln!(report,"=== DEVICE {attempted}: {} ===",path.to_string_lossy()).unwrap();
        match supervised(path) {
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
fn main(){
    let mut args=std::env::args_os().skip(1);
    let result=match (args.next(),args.next(),args.next()){
        (Some(a),None,None) if a=="--version"=>{println!("{}",env!("CARGO_PKG_VERSION"));Ok(())}
        (Some(a),Some(path),None) if a=="--parse-st2"=>{
            std::fs::read(path).map_err(|e|e.to_string()).and_then(|b|st2::parse_st2(&b).map_err(str::to_owned)).map(print_status)
        }
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--probe-epson"=>supervised(&path).map(|r|print!("{r}")),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--list-usb"=>discover(false),
        #[cfg(windows)]
        (Some(a),None,None) if a=="--probe-auto"=>discover(true),
        #[cfg(windows)]
        (Some(a),Some(path),None) if a=="--internal-epson-worker"=>{
            use usb_printer_collector::{transport::windows,providers::epson::session};
            let r=windows::open_l364(&path).map_err(|e|e.to_string()).and_then(session::collect);
            match r {Ok(s)=>{println!("D4_EXIT=OK");print_status(s);Ok(())},Err(e)=>{println!("ERROR={e}");Err(e)}}
        }
        _=>{eprintln!("Usage: usb-printer-collector --version | --parse-st2 FILE | --list-usb | --probe-auto | --probe-epson USBPRINT_PATH (Windows, experimental Epson 08D1 profile)");std::process::exit(2);}
    };
    if let Err(e)=result{eprintln!("{e}");std::process::exit(1);}
}
