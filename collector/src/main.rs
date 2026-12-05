fn main() {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(a), None) if a == "--version" => println!("{}", env!("CARGO_PKG_VERSION")),
        (Some(a), Some(path)) if a == "--parse-st2" && args.next().is_none() => {
            let result = std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| {
                usb_printer_collector::providers::epson::st2::parse_st2(&bytes).map_err(str::to_owned)
            });
            match result {
                Ok(status) => {
                    for (i, value) in status.paper_slots.iter().enumerate() {
                        println!("PAPER_SLOT_{i}={}", value.map(|v| v.to_string()).unwrap_or_else(|| "UNAVAILABLE".to_owned()));
                    }
                    println!("SEMANTICS_VERIFIED=false");
                    println!("GLPI_EXPORT=DISABLED");
                }
                Err(error) => { eprintln!("{error}"); std::process::exit(1); }
            }
        }
        _ => { eprintln!("Usage: usb-printer-collector --version | --parse-st2 FILE\nOffline parser only; USB collection not implemented."); std::process::exit(2); }
    }
}
