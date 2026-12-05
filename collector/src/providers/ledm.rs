//! Diagnostic HP ProductUsageDyn XML parsing. No network or USB transport.
//! Strict subset parser: reject DTDs, entities, ambiguous nesting and duplicates.
#[derive(Debug,Default,PartialEq,Eq)]
pub struct Usage {pub print_total:Option<u32>,pub print_mono:Option<u32>,pub print_color:Option<u32>,pub copy_total:Option<u32>,pub copy_mono:Option<u32>,pub copy_color:Option<u32>}
pub const GET_USAGE:&[u8]=b"GET /DevMgmt/ProductUsageDyn.xml HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
pub fn parse_usage(xml:&str)->Result<Usage,String>{
    if xml.len()>262144 || xml.contains("<!") || xml.contains('&'){return Err("unsupported LEDM XML or size".into());}
    let mut usage=Usage::default();
    let mut stack:Vec<&str>=Vec::new();
    let mut rest=xml;
    let mut root_seen=false;
    let mut root_closed=false;
    while let Some(pos)=rest.find('<'){
        let between=&rest[..pos];
        let text=between.trim();
        rest=&rest[pos+1..];
        let end=rest.find('>').ok_or("truncated XML tag")?;
        let tag=&rest[..end];rest=&rest[end+1..];
        if tag.starts_with('?'){if root_seen||!tag.ends_with('?'){return Err("invalid XML declaration".into());}continue;}
        if let Some(close)=tag.strip_prefix('/'){
            if stack.last().copied()!=Some(close){return Err("mismatched XML tag".into());}
            // Match only an immediate child of a known subunit.
            let parent=stack.len().checked_sub(2).and_then(|i|stack.get(i)).map(|s|s.rsplit(':').next().unwrap_or("")).unwrap_or("");
            let name=close.rsplit(':').next().unwrap_or("");
            let slot=match(parent,name){
                ("PrinterSubunit","TotalImpressions")=>Some(&mut usage.print_total),
                ("PrinterSubunit","MonochromeImpressions")=>Some(&mut usage.print_mono),
                ("PrinterSubunit","ColorImpressions")=>Some(&mut usage.print_color),
                ("CopyApplicationSubunit","TotalImpressions")=>Some(&mut usage.copy_total),
                ("CopyApplicationSubunit","MonochromeImpressions")=>Some(&mut usage.copy_mono),
                ("CopyApplicationSubunit","ColorImpressions")=>Some(&mut usage.copy_color),
                _=>None,
            };
            if let Some(slot)=slot{
                if text.is_empty()||!text.bytes().all(|b|b.is_ascii_digit()){return Err("invalid LEDM counter".into());}
                if slot.replace(text.parse().map_err(|_|"LEDM counter overflow")?).is_some(){return Err("ambiguous LEDM counter".into());}
            }
            stack.pop();if stack.is_empty(){root_closed=true;}
        } else {
            if root_closed{return Err("multiple XML roots".into());}
            let single=tag.ends_with('/');
            let name=tag.trim_end_matches('/').split_whitespace().next().ok_or("empty XML tag")?;
            if !name.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b':'|b'_'|b'-'|b'.')){return Err("invalid XML name".into());}
            if !root_seen{
                if name.rsplit(':').next()!=Some("ProductUsageDyn") || !text.is_empty(){return Err("unexpected LEDM document root".into());}
                root_seen=true;
            }
            if !single{stack.push(name);if stack.len()>32{return Err("XML nesting limit".into());}}
            else if stack.is_empty(){root_closed=true;}
        }
    }
    if !root_seen||!root_closed||!stack.is_empty()||!rest.trim().is_empty(){return Err("incomplete LEDM XML".into());}
    if usage==Usage::default(){return Err("no recognized LEDM counters".into());}
    Ok(usage)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn usage(){
        let xml=r#"<u:ProductUsageDyn xmlns:u="urn:test"><u:PrinterSubunit><u:TotalImpressions>150</u:TotalImpressions><u:MonochromeImpressions>100</u:MonochromeImpressions><u:ColorImpressions>50</u:ColorImpressions></u:PrinterSubunit><u:CopyApplicationSubunit><u:TotalImpressions>20</u:TotalImpressions></u:CopyApplicationSubunit></u:ProductUsageDyn>"#;
        let u=parse_usage(xml).unwrap();
        assert_eq!((u.print_total,u.print_mono,u.print_color,u.copy_total),(Some(150),Some(100),Some(50),Some(20)));
        assert!(parse_usage(&xml[..xml.len()-1]).is_err());
        assert!(parse_usage("<!DOCTYPE a><a/>").is_err());
        assert!(parse_usage("<a><PrinterSubunit><TotalImpressions>1</TotalImpressions><TotalImpressions>2</TotalImpressions></PrinterSubunit></a>").is_err());
    }
}
