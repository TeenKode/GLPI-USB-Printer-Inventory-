//! Fixed read-only vendor queries. Experimental until compared against hardware.
use std::io::{Read,Write};
const UEL:&[u8]=b"\x1b%-12345X";
const LIMIT:usize=32768;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Query { HpTotal,HpMono,HpColor,HpCopyMono,HpCopyColor,BrotherTracking,BrotherSupply,BrotherProduct,BrotherEngine,KyoceraTotal }
impl Query {
    pub fn name(self)->&'static str {match self{
        Self::HpTotal=>"HP_PML_TOTAL",Self::HpMono=>"HP_PML_MONO",Self::HpColor=>"HP_PML_COLOR",
        Self::HpCopyMono=>"HP_PML_COPY_MONO",Self::HpCopyColor=>"HP_PML_COPY_COLOR",
        Self::BrotherTracking=>"BROTHER_TRACKING",Self::BrotherSupply=>"BROTHER_SUPPLY",
        Self::BrotherProduct=>"BROTHER_PRODUCT",Self::BrotherEngine=>"BROTHER_ENGINE",Self::KyoceraTotal=>"KYOCERA_TOTAL"}}
    pub fn command(self)->&'static str {match self{
        Self::HpTotal=>r#"@PJL DMINFO ASCIIHEX="0000050104010205""#,
        Self::HpMono=>r#"@PJL DMINFO ASCIIHEX="0000050104010206""#,
        Self::HpColor=>r#"@PJL DMINFO ASCIIHEX="0000050104010207""#,
        Self::HpCopyMono=>r#"@PJL DMINFO ASCIIHEX="000005010202017A""#,
        Self::HpCopyColor=>r#"@PJL DMINFO ASCIIHEX="000005010202017B""#,
        Self::BrotherTracking=>"@PJL INFO TRACKING",Self::BrotherSupply=>"@PJL INFO BRSUPPLY",
        Self::BrotherProduct=>"@PJL INFO PRODINFO",Self::BrotherEngine=>"@PJL INFO ENGINE",
        Self::KyoceraTotal=>r#"@PJL KGETOBJ OBJ=".1.3.6.1.2.1.43.10.2.1.4.1.1""#}}
}
pub fn queries(manufacturer:&str)->&'static [Query]{
    use Query::*;
    match manufacturer.trim().to_ascii_uppercase().as_str(){
        "HP"|"HP INC."|"HEWLETT-PACKARD"=>&[HpTotal,HpMono,HpColor,HpCopyMono,HpCopyColor],
        "BROTHER"|"BROTHER INDUSTRIES, LTD."|"BROTHER INDUSTRIES, LTD"=>&[BrotherTracking,BrotherSupply,BrotherProduct,BrotherEngine],
        "KYOCERA"|"KYOCERA MITA"|"KYOCERA DOCUMENT SOLUTIONS"=>&[KyoceraTotal],
        _=>&[],
    }
}
fn token_ok(t:&str)->bool{!t.is_empty()&&t.len()<=60&&t.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-')}
pub fn request(query:Query,token:&str)->Result<Vec<u8>,String>{
    if !token_ok(token){return Err("invalid transaction token".into());}
    let mut out=UEL.to_vec();
    out.extend(format!("@PJL\r\n@PJL ECHO {token}\r\n{}\r\n@PJL ECHO END-{token}\r\n",query.command()).bytes());
    out.extend_from_slice(UEL);
    Ok(out)
}
// Keep the exact framed bytes, without assuming the vendor's reply schema.
// Only delimiters that match both fresh transaction tokens are accepted.
pub fn framed_reply(raw:&[u8],token:&str)->Result<Option<Vec<u8>>,String>{
    if !token_ok(token)||raw.len()>LIMIT{return Err("vendor response bounds".into());}
    let start=format!("@PJL ECHO {token}");
    let end=format!("@PJL ECHO END-{token}");
    let mut opened=false;
    let mut closed=false;
    let mut body=Vec::new();
    for record in raw.split_inclusive(|b|*b==12){
        if record.last()!=Some(&12){break;}
        let mut trimmed=&record[..record.len()-1];
        while trimmed.first().is_some_and(|b|matches!(*b,b'\r'|b'\n'|b' ')){trimmed=&trimmed[1..];}
        if let Some(v)=trimmed.strip_prefix(UEL){trimmed=v;}
        while trimmed.first().is_some_and(|b|matches!(*b,b'\r'|b'\n'|b' ')){trimmed=&trimmed[1..];}
        while trimmed.last().is_some_and(|b|matches!(*b,b'\r'|b'\n'|b' ')){trimmed=&trimmed[..trimmed.len()-1];}
        if trimmed==start.as_bytes(){
            if opened{return Err("duplicate opening echo".into());}
            opened=true;
        }else if trimmed==end.as_bytes(){
            if !opened||closed||body.is_empty(){return Err("unexpected closing echo or empty reply".into());}
            closed=true;
        }else if opened&&!closed{body.extend_from_slice(record);}
    }
    Ok(if closed{Some(body)}else{None})
}
pub fn exchange<T:Read+Write>(io:&mut T,query:Query,token:&str)->Result<Vec<u8>,String>{
    let tx=request(query,token)?;
    if io.write(&tx).map_err(|e|format!("vendor TX: {e}"))?!=tx.len(){return Err("short vendor write; no retry".into());}
    let mut raw=Vec::new();let mut empty=0;
    for _ in 0..32 {
        let mut buf=[0;1024];
        let n=io.read(&mut buf).map_err(|e|format!("vendor RX: {e}"))?;
        if n==0{empty+=1;if empty>=6{break;}std::thread::sleep(std::time::Duration::from_millis(50));continue;}
        empty=0;
        if raw.len()+n>LIMIT{return Err("vendor reply too large".into());}
        raw.extend_from_slice(&buf[..n]);
        if let Some(reply)=framed_reply(&raw,token)?{return Ok(reply);}
    }
    Err("vendor reply not synchronized".into())
}
/// Parse only exact named unsigned decimal fields, leaving missing fields absent.
/// Raw diagnostic remains authoritative until vendor formats are tested.
pub fn named_counters(raw:&[u8])->Result<Vec<(&'static str,u32)>,String>{
    const FIELDS:&[&str]=&["LAS_PAGECOUNT_TOTAL","LAS_PAGECOUNT_MONO_TOTAL","LAS_PAGECOUNT_PCPRINT_MONO","LAS_PAGECOUNT_PCPRINT_COLOR","INK_PAGECOUNT_TOTAL","TotalPagesPrinted","TotalMonochromePagesPrinted","TotalColorPagesPrinted","CopyMonoPagesPrinted","CopyColorPagesPrinted"];
    let text=std::str::from_utf8(raw).map_err(|_|"non-text vendor reply")?;
    let mut values:Vec<(&'static str,u32)>=Vec::new();
    for line in text.lines(){
        let Some((key,value))=line.trim().split_once('=') else{continue;};
        let Some(&key)=FIELDS.iter().find(|&&f|f.eq_ignore_ascii_case(key.trim())) else{continue;};
        let value=value.trim().trim_end_matches('\x0c').trim();
        if value.is_empty()||!value.bytes().all(|b|b.is_ascii_digit()){return Err("invalid vendor counter".into());}
        if values.iter().any(|(k,_)|*k==key){return Err("duplicate vendor counter".into());}
        values.push((key,value.parse().map_err(|_|"vendor counter overflow")?));
    }
    Ok(values)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn fixed_commands_and_gates(){
        assert_eq!(queries("HP").len(),5);assert_eq!(queries("Brother").len(),4);assert_eq!(queries("Kyocera").len(),1);assert!(queries("Pantum").is_empty());
        assert!(request(Query::HpTotal,"bad\n").is_err());
        assert!(request(Query::KyoceraTotal,"T").unwrap().ends_with(UEL));
    }
    #[test]fn framing(){
        let raw=b"old\x0c@PJL ECHO T\r\n\x0cLAS_PAGECOUNT_TOTAL=123\r\n\x0c@PJL ECHO END-T\r\n\x0c";
        let body=framed_reply(raw,"T").unwrap().unwrap();
        assert_eq!(named_counters(&body).unwrap(),vec![("LAS_PAGECOUNT_TOTAL",123)]);
        assert_eq!(framed_reply(&raw[..raw.len()-1],"T").unwrap(),None);
        assert_eq!(framed_reply(raw,"X").unwrap(),None);
        assert!(named_counters(b"LAS_PAGECOUNT_TOTAL=1\nLAS_PAGECOUNT_TOTAL=2").is_err());
        assert!(named_counters(b"LAS_PAGECOUNT_TOTAL=-1").is_err());
    }
}
