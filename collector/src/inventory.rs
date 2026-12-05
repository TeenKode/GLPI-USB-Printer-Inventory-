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
