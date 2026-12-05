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

/// Detect Epson interface paths without authorizing I/O on them.
pub fn is_epson_interface(path: &str, suffix:&str) -> bool {
    let s=path.to_ascii_lowercase();
    if s.contains('\0') || !s.ends_with(suffix) { return false; }
    let Some(tail)=s.strip_prefix(r"\\?\usb#vid_04b8&pid_") else {return false;};
    let Some((hardware,instance))=tail.split_once('#') else {return false;};
    let Some(instance)=instance.strip_suffix(suffix) else {return false;};
    if instance.is_empty() || instance.contains('#') {return false;}
    let (pid,mi)=hardware.split_once("&mi_").map_or((hardware,None),|(p,m)|(p,Some(m)));
    pid.len()==4 && pid.bytes().all(|b|b.is_ascii_hexdigit())
        && mi.map_or(true,|m|m.len()==2 && m.bytes().all(|b|b.is_ascii_hexdigit()))
}

pub fn is_epson_usbprint(path:&str)->bool {is_epson_interface(path,USBPRINT_SUFFIX)}

/// Validate a generic USBPRINT path for explicitly requested printer diagnostics.
pub fn is_usbprint_path(path:&str)->bool {
    let s=path.to_ascii_lowercase();
    if s.contains('\0') || !s.ends_with(USBPRINT_SUFFIX){return false;}
    let Some(tail)=s.strip_prefix(r"\\?\usb#vid_") else{return false;};
    let Some((vid,_))=tail.split_once("&pid_") else{return false;};
    if vid.len()!=4 || !vid.bytes().all(|b|b.is_ascii_hexdigit()){return false;}
    is_epson_usbprint(&s.replacen(&format!("vid_{vid}&pid_"),"vid_04b8&pid_",1))
}

/// IEEE1284 identity is evidence of capabilities, not of counter semantics.
#[derive(Debug,PartialEq,Eq)]
pub struct EpsonIdentity<'a> {
    pub manufacturer: &'a str,
    pub model: &'a str,
    pub commands: &'a str,
}
impl EpsonIdentity<'_> {
    pub fn has(&self,wanted:&str)->bool {
        self.commands.split(',').any(|c|c.trim().eq_ignore_ascii_case(wanted))
    }
    pub fn protocol(&self)->&'static str {
        match (self.has("BDC"),self.has("D4"),self.has("END4")) {
            (true,true,true)=>"D4_BDC_AND_END4",
            (true,true,false)=>"D4_BDC",
            (_,_,true)=>"END4_UNVALIDATED",
            (true,false,false)=>"BDC_ONLY_UNVALIDATED",
            _=>"UNKNOWN",
        }
    }
}

/// Restrict managed polling to the physically tested retail model and USB interface.
pub fn is_l364_pilot(path:&str,id:&EpsonIdentity<'_>)->bool {
    is_usbprint_path(path) && is_epson_08d1(path)
        && id.manufacturer.eq_ignore_ascii_case("EPSON")
        && id.model.eq_ignore_ascii_case("L364 Series")
        && id.has("D4") && id.has("BDC")
}

pub fn parse_printer_identity(raw:&[u8])->Result<EpsonIdentity<'_>, &'static str> {
    if raw.len()<3 {return Err("short IEEE1284 identity");}
    let payload=&raw[2..];
    let end=payload.iter().position(|&b|b==0).unwrap_or(payload.len());
    // USB class specification uses big endian and includes the prefix.
    // The Windows IOCTL documents the returned length and a NUL, but does
    // not specify byte order or inclusion of the prefix/terminator.
    // Accept bounded alternate conventions only when the entire ID fits.
    if payload[end..].iter().any(|&b|b!=0){return Err("unexpected IEEE1284 tail");}
    let terminator=usize::from(end<payload.len());
    let lengths=[end,end+2,end+terminator,end+2+terminator];
    let be=usize::from(u16::from_be_bytes([raw[0],raw[1]]));
    let le=usize::from(u16::from_le_bytes([raw[0],raw[1]]));
    // Physical L364 trace: 164 returned bytes, prefix A4 A4, 162 ASCII
    // bytes. Permit repeated full-length byte only for exact short packets.
    let repeated_len=raw.len()<=255 && raw[0]==raw[1]
        && usize::from(raw[0])==raw.len() && end==payload.len();
    if !lengths.contains(&be) && !lengths.contains(&le) && !repeated_len {
        return Err("IEEE1284 length mismatch");
    }
    let id=std::str::from_utf8(&payload[..end]).map_err(|_|"invalid IEEE1284 identity")?.trim();
    if !id.bytes().all(|b|(32..=126).contains(&b)) {return Err("non-printable IEEE1284 identity");}
    if !id.ends_with(';'){return Err("incomplete IEEE1284 identity");}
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
    let manufacturer=manufacturer.filter(|m|!m.is_empty()).ok_or("manufacturer not identified")?;
    let model=model.filter(|m|!m.is_empty()).ok_or("model not identified")?;
    Ok(EpsonIdentity{manufacturer,model,commands:commands.unwrap_or("")})
}

pub fn parse_epson_identity(raw:&[u8])->Result<EpsonIdentity<'_>, &'static str> {
    let id=parse_printer_identity(raw)?;
    if !id.manufacturer.eq_ignore_ascii_case("EPSON"){return Err("manufacturer not confirmed");}
    Ok(id)
}
pub fn epson_d4_identity(raw:&[u8])->Result<EpsonIdentity<'_>, &'static str> {
    let id=parse_epson_identity(raw)?;
    if !id.has("D4") || !id.has("BDC"){return Err("D4/BDC not advertised");}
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
        fn packet(id:&str)->Vec<u8>{
            let mut raw=((id.len()+2) as u16).to_be_bytes().to_vec();
            raw.extend_from_slice(id.as_bytes());
            raw.push(0);
            raw
        }
        let raw=packet("MFG:EPSON;MDL:L3250;CMD:ESCPL2,BDC,D4,END4;");
        let id=epson_d4_identity(&raw).unwrap();
        assert_eq!(id.model,"L3250");
        assert_eq!(id.protocol(),"D4_BDC_AND_END4");
        let raw=packet("MANUFACTURER:EPSON;MODEL:XP test;COMMAND SET:BDC,END4;");
        assert_eq!(parse_epson_identity(&raw).unwrap().protocol(),"END4_UNVALIDATED");
        assert!(epson_d4_identity(&raw).is_err());
        let raw=packet("MFG:EPSON;MDL:Other;");
        assert_eq!(parse_epson_identity(&raw).unwrap().protocol(),"UNKNOWN");
        for bad in ["MFG:OTHER;MDL:L3250;CMD:BDC,D4;","MFG:EPSON;CMD:BDC,D4;","MFG:EPSON;MFG:EPSON;MDL:L3250;CMD:BDC,D4;","MFG:EPSON;MDL:L3250;CMD:BDC,D4"] {
            assert!(parse_epson_identity(&packet(bad)).is_err());
        }
        let mut raw=packet("MFG:EPSON;MDL:L3250;CMD:BDC,D4;");
        raw[1]+=7;
        assert!(parse_epson_identity(&raw).is_err());
    }
    #[test]
    fn windows_identity_length_conventions(){
        let id=b"MFG:EPSON;MDL:L364;CMD:BDC,D4;";
        for nul in [false,true]{
            for include_prefix in [false,true]{
                for include_nul in [false,true]{
                    if include_nul&&!nul{continue;}
                    let len=(id.len()+if include_prefix{2}else{0}+usize::from(include_nul)) as u16;
                    for le in [false,true]{
                        let mut raw=if le{len.to_le_bytes()}else{len.to_be_bytes()}.to_vec();
                        raw.extend_from_slice(id);
                        if nul{raw.push(0);}
                        assert_eq!(epson_d4_identity(&raw).unwrap().model,"L364");
                        let mut bad=raw.clone();bad[0]=0xff;bad[1]=0xff;
                        assert!(parse_printer_identity(&bad).is_err());
                        let mut bad=raw.clone();bad.extend_from_slice(b"\0X");
                        assert!(parse_printer_identity(&bad).is_err());
                    }
                }
            }
        }
    }
    #[test]
    fn managed_pilot_requires_model_path_and_capability(){
        let path=format!(r"\\?\USB#VID_04B8&PID_08D1&MI_01#instance{}",USBPRINT_SUFFIX);
        let id=EpsonIdentity{manufacturer:"EPSON",model:"L364 Series",commands:"ESCPL2,BDC,D4,END4"};
        assert!(is_l364_pilot(&path,&id));
        assert!(!is_l364_pilot(&path.replace("08D1","0000"),&id));
        assert!(!is_l364_pilot(&path,&EpsonIdentity{model:"L365 Series",..id}));
        let no_d4=EpsonIdentity{manufacturer:"EPSON",model:"L364 Series",commands:"BDC"};
        assert!(!is_l364_pilot(&path,&no_d4));
    }
    #[test]
    fn physical_l364_repeated_length_prefix(){
        let mut raw=vec![0xa4,0xa4];
        raw.extend_from_slice(b"MFG:EPSON;CMD:ESCPL2,BDC,D4,D4PX,END4;MDL:L364 Series;CLS:PRINTER;DES:EPSON L364 Series;CID:EpsonStd10;FID:FXN,DPN,WFN,ETN,AFN,DAN,WRN;RID:00;DDS:011180;ELG:0E64;");
        assert_eq!(raw.len(),164);
        let id=epson_d4_identity(&raw).unwrap();
        assert_eq!(id.manufacturer,"EPSON");
        assert_eq!(id.model,"L364 Series");
        assert_eq!(id.protocol(),"D4_BDC_AND_END4");
        assert!(id.has("D4PX"));
        assert!(parse_printer_identity(&raw[..raw.len()-1]).is_err());
        let mut bad=raw.clone();bad[1]=0xa3;
        assert!(parse_printer_identity(&bad).is_err());
        let mut bad=raw.clone();bad.extend_from_slice(b"X;");
        assert!(parse_printer_identity(&bad).is_err());
        let mut bad=raw.clone();bad[20]=0;
        assert!(parse_printer_identity(&bad).is_err());
    }
    #[test]
    fn generic_printer_and_additional_interface_paths(){
        let p=format!(r"\\?\USB#VID_03F0&PID_1234#instance{}",USBPRINT_SUFFIX);
        assert!(is_usbprint_path(&p));
        assert!(!is_epson_usbprint(&p));
        assert!(!is_usbprint_path(&p.replace("03F0","XYZ0")));
        let suffix="#{a5cd7fef-35b7-11d0-b420-00c04f79aaf1}";
        let p=format!(r"\\?\USB#VID_04B8&PID_1234&MI_02#instance{suffix}");
        assert!(is_epson_interface(&p,suffix));
        assert!(!is_usbprint_path(&p));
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
