//! Versioned diagnostic observations. No GLPI writes are authorized by schema v1.
use std::fmt::Write;

pub fn quote(value: &str) -> String {
    let mut out=String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{00}'..='\u{1f}' => {write!(out,"\\u{:04x}",c as u32).unwrap();}
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub struct Observation<'a> {
    pub provider: &'a str,
    pub hardware_profile: &'a str,
    pub serial: Option<&'a str>,
    pub raw_format: &'a str,
    pub raw_counters: &'a [Option<u32>],
}
impl Observation<'_> {
    pub fn to_json(&self) -> String {
        let raw=self.raw_counters.iter().map(|v|v.map(|n|n.to_string()).unwrap_or_else(||"null".into())).collect::<Vec<_>>().join(",");
        let serial=self.serial.map(quote).unwrap_or_else(||"null".into());
        format!(
            "{{\"provider\":{},\"hardware_profile\":{},\"serial\":{},\"source\":\"usb\",\"raw_format\":{},\"raw_counters\":[{}],\"semantics_verified\":false,\"counters\":{{\"total_impressions\":null,\"color_impressions\":null,\"monochrome_impressions\":null,\"blank_impressions\":null,\"sheets\":null}}}}",
            quote(self.provider),quote(self.hardware_profile),serial,quote(self.raw_format),raw)
    }
}
pub fn epson_observation(status:&crate::providers::epson::st2::EpsonStatus)->String{
    Observation{provider:"epson",hardware_profile:"04b8:08d1:mi01",serial:status.serial.as_deref(),raw_format:"st2-paper-36-le32",raw_counters:&status.paper_slots}.to_json()
}
/// Native Printer inventory shape for review only. The caller must first
/// verify the exact L364 hardware identity and successful D4 cleanup.
/// No transport, file upload, or approval is provided here.
pub fn l364_native_preview(status:&crate::providers::epson::st2::EpsonStatus)->Result<String,&'static str>{
    l364_preview_with_identity(status,None)
}

/// Keep Windows inventory identity distinct from the hardware serial.
pub fn l364_preview_with_identity(status:&crate::providers::epson::st2::EpsonStatus,association:Option<&crate::transport::usb_identity::Association>)->Result<String,&'static str>{
    let serial=status.serial.as_deref().ok_or("missing serial")?;
    if !(4..=64).contains(&serial.len()) || !serial.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){
        return Err("invalid serial for preview");
    }
    let (total,color,mono)=crate::providers::epson::st2::candidate_impressions(status).ok_or("missing or overflowing candidate counters")?;
    let inventory_serial=association.map_or(serial,|a|a.inventory_serial.as_str());
    let identity=association.map(|a|format!(r#","usb_identity":{{"hardware_serial":{},"inventory_serial":{},"container_id":{},"port":{}}}"#,quote(serial),quote(&a.inventory_serial),quote(&a.container_id),quote(&a.port))).unwrap_or_default();
    // Wrap the proposed inventory so stdout cannot accidentally be passed
    // directly to the injector as a valid Printer inventory.
    Ok(format!(r#"{{"preview_only":true,"glpi_export_allowed":false,"absolute_total_verified":false,"copy_semantics_verified":false{},"proposed_inventory":{{"deviceid":{},"itemtype":"Printer","partial":true,"action":"inventory","content":{{"versionclient":{},"network_device":{{"type":"Printer","name":"EPSON L364 Series","serial":{},"manufacturer":"EPSON","model":"L364 Series"}},"pagecounters":{{"total":{},"black":{},"color":{}}}}}}}}}"#,
        identity,quote(&format!("USBPI-PREVIEW-EPSON-L364-{inventory_serial}")),quote(concat!("USBPrinterInventory-",env!("CARGO_PKG_VERSION"))),quote(inventory_serial),total,mono,color))
}

/// Identity-only observations are useful for centrally prioritizing new
/// providers, but must never masquerade as measured counter records.
pub fn identity_only(manufacturer:&str,model:&str,commands:&str)->String{
    format!(r#"{{"manufacturer":{},"model":{},"command_set":{},"status":"identity_only","glpi_export_allowed":false}}"#,
        quote(manufacturer),quote(model),quote(commands))
}
pub fn managed_report(host:&str,timestamp:u64,source:&str,detected:usize,observations:&[String],identities:&[String],errors:&[String])->String{
    let mut json=report(host,timestamp,source,detected,observations.len(),observations,errors);
    json.pop(); // report always returns a complete JSON object
    write!(json,",\"identity_only\":[{}]}}",identities.join(",")).unwrap();
    json
}

pub fn report(host:&str, timestamp:u64, source:&str, detected:usize, supported:usize, observations:&[String], errors:&[String]) -> String {
    let status=if errors.is_empty(){"ok"}else if observations.is_empty(){"error"}else{"partial"};
    format!("{{\"schema_version\":1,\"collector_version\":{},\"host\":{},\"observed_at_unix\":{},\"collection_mode\":{},\"status\":{},\"usb_interfaces\":{},\"supported_interfaces\":{},\"glpi_export_allowed\":false,\"printers\":[{}],\"errors\":[{}]}}",
        quote(env!("CARGO_PKG_VERSION")),quote(host),timestamp,quote(source),quote(status),detected,supported,observations.join(","),errors.iter().map(|e|quote(e)).collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escaping(){
        assert_eq!(quote("a\"\\\n\u{0}я"),r#""a\"\\\u000a\u0000я""#);
    }
    #[test]
    fn managed_identity_is_not_counted_as_supported(){
        let id=identity_only("Pantum","M6500","PJL");
        let r=managed_report("host",123,"glpi_managed_dry_run",1,&[],&[id],&[]);
        assert!(r.contains(r#""supported_interfaces":0"#));
        assert!(r.contains(r#""printers":[]"#));
        assert!(r.contains(r#""identity_only":[{"manufacturer":"Pantum","model":"M6500","command_set":"PJL","status":"identity_only","glpi_export_allowed":false}]"#));
    }
    #[test]
    fn native_preview_is_wrapped_and_omits_unknown_fields(){
        use crate::providers::epson::st2::EpsonStatus;
        let mut status=EpsonStatus{serial:Some("TEST1234".into()),paper_slots:vec![None,None,Some(22),Some(85),Some(310),None,Some(525),Some(0)],semantics_verified:false};
        let p=l364_native_preview(&status).unwrap();
        assert!(p.starts_with(r#"{"preview_only":true,"glpi_export_allowed":false,"absolute_total_verified":false,"copy_semantics_verified":false,"proposed_inventory":"#.trim_end_matches('"')));
        assert!(p.contains(r#""pagecounters":{"total":107,"black":85,"color":22}"#));
        assert!(!p.contains("scanned"));
        assert!(!p.contains("copytotal"));
        let a=crate::transport::usb_identity::Association{inventory_serial:"41424344".into(),container_id:"{12345678-1234-1234-1234-123456789abc}".into(),port:"USB001".into()};
        let matched=l364_preview_with_identity(&status,Some(&a)).unwrap();
        assert!(matched.contains(r#""hardware_serial":"TEST1234""#));
        assert!(matched.contains(r#""serial":"41424344""#));
        status.serial=None;
        assert!(l364_native_preview(&status).is_err());
        status.serial=Some("TEST1234".into());
        status.paper_slots[2]=Some(u32::MAX);
        assert!(l364_native_preview(&status).is_err());
    }
    #[test]
    fn unverified_counters_never_promoted(){
        let o=Observation{provider:"epson",hardware_profile:"test",serial:Some("T\"1"),raw_format:"st2",raw_counters:&[None,Some(0),Some(44962)]}.to_json();
        assert!(o.contains(r#""raw_counters":[null,0,44962]"#));
        assert!(o.contains(r#""total_impressions":null"#));
        assert!(o.contains(r#""semantics_verified":false"#));
        let r=report("host",123,"live",1,1,&[o],&["failure".into()]);
        assert!(r.contains(r#""status":"partial""#));
        assert!(r.contains(r#""glpi_export_allowed":false"#));
    }
}
