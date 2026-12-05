//! Experimental PJL lifetime count readback. No configuration commands.
use std::io::{Read,Write};
const UEL:&[u8]=b"\x1b%-12345X";
const MAX_REPLY:usize=8192;
fn valid_token(token:&str)->bool{
    !token.is_empty() && token.len()<=64 && token.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-')
}
pub fn request(token:&str)->Result<Vec<u8>,String>{
    if !valid_token(token){return Err("invalid PJL synchronization token".into());}
    let mut out=UEL.to_vec();
    out.extend_from_slice(format!("@PJL\r\n@PJL ECHO {token}\r\n@PJL INFO PAGECOUNT\r\n@PJL ECHO END-{token}\r\n").as_bytes());
    out.extend_from_slice(UEL);
    Ok(out)
}
/// Require a fresh ECHO, an exact INFO category and a complete FF-terminated
/// reply. Never treat unsolicited PAGE/JOB status, or arbitrary numbers, as
/// the lifetime engine counter. No model semantics are promoted here.
pub fn parse_reply(raw:&[u8],token:&str)->Result<Option<u32>,String>{
    if !valid_token(token)||raw.len()>MAX_REPLY{return Err("invalid PJL response bounds".into());}
    let text=std::str::from_utf8(raw).map_err(|_|"non-text PJL reply")?;
    let echo=format!("@PJL ECHO {token}");
    let end_echo=format!("@PJL ECHO END-{token}");
    let mut synchronized=false;
    let mut completed=false;
    let mut result=None;
    for record in text.split_inclusive('\x0c'){
        if !record.ends_with('\x0c'){break;}
        let record=record.trim_end_matches('\x0c').trim_matches(['\r','\n',' ']);
        let record=record.strip_prefix("\x1b%-12345X").unwrap_or(record).trim();
        if record==echo{
            if synchronized{return Err("duplicate PJL synchronization".into());}
            synchronized=true;continue;
        }
        if record==end_echo{
            if !synchronized || completed || result.is_none(){return Err("unexpected PJL closing synchronization".into());}
            completed=true;continue;
        }
        if !synchronized{continue;}
        let mut lines=record.lines().map(str::trim).filter(|l|!l.is_empty());
        if lines.next()!=Some("@PJL INFO PAGECOUNT"){continue;}
        if completed || result.is_some(){return Err("duplicate PJL page counter".into());}
        let value=lines.next().ok_or("missing PJL counter")?;
        let value=value.strip_prefix("PAGECOUNT=").unwrap_or(value).trim();
        if value.is_empty()||!value.bytes().all(|b|b.is_ascii_digit())||lines.next().is_some(){return Err("invalid PJL page counter".into());}
        result=Some(value.parse::<u32>().map_err(|_|"PJL counter overflow")?);
    }
    Ok(if completed{result}else{None})
}
pub fn collect<T:Read+Write>(mut io:T,token:&str)->Result<u32,String>{
    let query=request(token)?;
    let sent=io.write(&query).map_err(|e|format!("PJL TX: {e}"))?;
    if sent!=query.len(){return Err("short PJL write; no retry".into());}
    let mut reply=Vec::new();
    let mut empty=0;
    for _ in 0..32{
        let mut buf=[0;1024];
        let n=io.read(&mut buf).map_err(|e|format!("PJL RX: {e}"))?;
        if n==0{
            empty+=1;
            if empty>=6{break;}
            std::thread::sleep(std::time::Duration::from_millis(50));
            continue;
        }
        empty=0;
        if reply.len()+n>MAX_REPLY{return Err("PJL response too large".into());}
        reply.extend_from_slice(&buf[..n]);
        if let Some(count)=parse_reply(&reply,token)?{return Ok(count);}
    }
    Err("PJL synchronized page counter unavailable".into())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn synchronized_readback(){
        for value in ["PAGECOUNT=183933","183933","0"] {
            let raw=format!("@PJL ECHO TEST-1\r\n\x0c@PJL INFO PAGECOUNT\r\n{value}\r\n\x0c@PJL ECHO END-TEST-1\r\n\x0c");
            assert_eq!(parse_reply(raw.as_bytes(),"TEST-1").unwrap(),Some(if value=="0"{0}else{183933}));
            assert_eq!(parse_reply(&raw.as_bytes()[..raw.len()-1],"TEST-1").unwrap(),None);
            assert_eq!(parse_reply(raw.as_bytes(),"TEST-2").unwrap(),None);
        }
        assert_eq!(parse_reply(b"@PJL INFO PAGECOUNT\r\n1\r\n\x0c","TEST-1").unwrap(),None);
        assert_eq!(parse_reply(b"@PJL ECHO TEST-1\r\n\x0c@PJL USTATUS PAGE\r\n1\r\n\x0c","TEST-1").unwrap(),None);
        for value in ["-1","4294967296","123 extra","NA","1\r\n2"]{
            let raw=format!("@PJL ECHO TEST-1\r\n\x0c@PJL INFO PAGECOUNT\r\n{value}\r\n\x0c");
            assert!(parse_reply(raw.as_bytes(),"TEST-1").is_err());
        }
        assert_eq!(parse_reply(b"@PJL ECHO TEST-1\r\n\x0c@PJL INFO PAGECOUNT\r\n123\r\n\x0c","TEST-1").unwrap(),None);
        assert!(parse_reply(b"@PJL ECHO TEST-1\r\n\x0c@PJL INFO PAGECOUNT\r\n1\r\n\x0c@PJL INFO PAGECOUNT\r\n2\r\n\x0c@PJL ECHO END-TEST-1\r\n\x0c","TEST-1").is_err());
        assert!(request("bad\r\n").is_err());
        assert!(request("TEST-1").unwrap().ends_with(UEL));
    }
    #[test]
    fn fragmented_reply(){
        struct Mock{rx:std::io::Cursor<Vec<u8>>,tx:Vec<u8>}
        impl Read for Mock{fn read(&mut self,b:&mut[u8])->std::io::Result<usize>{let n=b.len().min(7);self.rx.read(&mut b[..n])}}
        impl Write for Mock{fn write(&mut self,b:&[u8])->std::io::Result<usize>{self.tx.extend_from_slice(b);Ok(b.len())}fn flush(&mut self)->std::io::Result<()>{Ok(())}}
        let mut io=Mock{rx:std::io::Cursor::new(b"@PJL ECHO TEST-1\r\n\x0c@PJL INFO PAGECOUNT\r\n123\r\n\x0c@PJL ECHO END-TEST-1\r\n\x0c".to_vec()),tx:vec![]};
        assert_eq!(collect(&mut io,"TEST-1").unwrap(),123);
        assert_eq!(io.tx,request("TEST-1").unwrap());
    }
}
