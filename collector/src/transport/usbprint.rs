//! USBPRINT path classification and bounded MULTI_SZ parsing.
pub const USBPRINT_SUFFIX: &str = "#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}";

/// This VID/PID identifies a hardware family, not an individual retail model.
/// Only the L364 has a physical PowerShell test trace so far.
pub fn is_epson_08d1(path: &str) -> bool {
    let s = path.to_ascii_lowercase();
    s.starts_with(r"\\?\usb#vid_04b8&pid_08d1&mi_01#")
        && s.ends_with(USBPRINT_SUFFIX)
        && !s.contains('\0')
}

/// Detect all Epson USBPRINT interfaces, including non-composite devices.
pub fn is_epson_usbprint(path: &str) -> bool {
    let s=path.to_ascii_lowercase();
    if s.contains('\0') || !s.ends_with(USBPRINT_SUFFIX) { return false; }
    let Some(tail)=s.strip_prefix(r"\\?\usb#vid_04b8&pid_") else {return false;};
    let Some((hardware,instance))=tail.split_once('#') else {return false;};
    let Some(instance)=instance.strip_suffix(USBPRINT_SUFFIX) else {return false;};
    if instance.is_empty() || instance.contains('#') {return false;}
    let (pid,mi)=hardware.split_once("&mi_").map_or((hardware,None),|(p,m)|(p,Some(m)));
    pid.len()==4 && pid.bytes().all(|b|b.is_ascii_hexdigit())
        && mi.map_or(true,|m|m.len()==2 && m.bytes().all(|b|b.is_ascii_hexdigit()))
}

/// Require explicit Epson manufacturer and D4/BDC capabilities before an
/// operator-directed experimental probe on an unvalidated hardware family.
pub fn epson_d4_identity(raw: &[u8]) -> Result<&str,&'static str> {
    if raw.len()<3 {return Err("short IEEE1284 identity");}
    let payload=&raw[2..];
    let end=payload.iter().position(|&b|b==0).unwrap_or(payload.len());
    let id=std::str::from_utf8(&payload[..end]).map_err(|_|"invalid IEEE1284 identity")?.trim_end_matches(['\r','\n']);
    if !id.bytes().all(|b|(32..=126).contains(&b)) {return Err("non-printable IEEE1284 identity");}
    let mut manufacturer=None;
    let mut model=None;
    let mut commands=None;
    for field in id.split(';') {
        if let Some((key,value))=field.split_once(':') {
            let slot=match key.trim().to_ascii_uppercase().as_str(){
                "MFG"|"MANUFACTURER"=>&mut manufacturer,
                "MDL"|"MODEL"=>&mut model,
                "CMD"|"COMMAND SET"=>&mut commands,
                _=>continue,
            };
            if slot.replace(value.trim()).is_some(){return Err("duplicate IEEE1284 identity field");}
        }
    }
    if !manufacturer.is_some_and(|m|m.eq_ignore_ascii_case("EPSON")) {return Err("manufacturer not confirmed");}
    if !model.is_some_and(|m|!m.is_empty()){return Err("model not identified");}
    let commands=commands.ok_or("missing IEEE1284 command set")?;
    let has=|wanted:&str|commands.split(',').any(|c|c.trim().eq_ignore_ascii_case(wanted));
    if !has("D4") || !has("BDC") {return Err("D4/BDC not advertised");}
    Ok(id)
}

pub fn split_multisz(data: &[u16]) -> Result<Vec<&[u16]>, &'static str> {
    let mut paths = Vec::new();
    let mut rest = data;
    loop {
        let end = rest.iter().position(|&c| c == 0).ok_or("unterminated MULTI_SZ")?;
        if end == 0 {
            if rest.iter().any(|&c| c != 0) { return Err("unexpected MULTI_SZ tail"); }
            return Ok(paths);
        }
        paths.push(&rest[..end]);
        rest = &rest[end+1..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usbprint_profile() {
        let path = format!(r"\\?\USB#VID_04B8&PID_08D1&MI_01#test{}", USBPRINT_SUFFIX);
        assert!(is_epson_08d1(&path));
        assert!(!is_epson_08d1(&path.replace("08D1","0000")));
        assert!(!is_epson_08d1(&path.replace("MI_01","MI_00")));
        assert!(!is_epson_08d1(&(path.clone()+"\0")));
        assert!(!is_epson_08d1("USB001"));
    }
    #[test]
    fn epson_family_and_capability_gate(){
        for hw in ["VID_04B8&PID_118A&MI_01","VID_04B8&PID_130A","vid_04b8&pid_1103&mi_00"] {
            let p=format!(r"\\?\USB#{hw}#instance{}",USBPRINT_SUFFIX);
            assert!(is_epson_usbprint(&p));
            assert!(!is_epson_08d1(&p));
            assert!(!is_epson_usbprint(&p.replace("04B8","1234").replace("04b8","1234")));
        }
        for hw in ["VID_04B8&PID_123","VID_04B8&PID_123Z","VID_04B8&PID_1234&MI_0","VID_04B8&PID_1234&MI_01&OTHER"] {
            assert!(!is_epson_usbprint(&format!(r"\\?\USB#{hw}#instance{}",USBPRINT_SUFFIX)));
        }
        assert!(epson_d4_identity(b"\0\x40MFG:EPSON;MDL:L3250;CMD:ESCPL2,BDC,D4,END4;\0").is_ok());
        for bad in [&b"\0\x40MFG:EPSON;MDL:L3250;CMD:BDC,END4;"[..],&b"\0\x40MFG:OTHER;MDL:L3250;CMD:BDC,D4;"[..],&b"\0\x40MFG:EPSON;CMD:BDC,D4;"[..],&b"\0\x40MFG:EPSON;MFG:EPSON;MDL:L3250;CMD:BDC,D4;"[..]] {
            assert!(epson_d4_identity(bad).is_err());
        }
    }
    #[test]
    fn multisz() {
        assert!(split_multisz(&[0]).unwrap().is_empty());
        assert_eq!(split_multisz(&[65,0,66,67,0,0]).unwrap(),vec![&[65u16][..],&[66u16,67][..]]);
        for data in [&[][..],&[65][..],&[65,0][..],&[0,65,0][..]] {
            assert!(split_multisz(data).is_err());
        }
    }
}
