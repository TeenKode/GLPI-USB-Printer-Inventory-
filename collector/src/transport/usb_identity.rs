//! Pure USB identity association rules; never decode or guess a serial.
#[derive(Debug,PartialEq,Eq)]
pub struct Association{
    pub inventory_serial:String,
    pub container_id:String,
    pub port:String,
}
pub fn interface_parts(path:&str)->Result<(&str,&str,&str),&'static str>{
    if !super::usbprint::is_usbprint_path(path){return Err("invalid USBPRINT path");}
    let mut parts=path.get(8..).ok_or("invalid USB path prefix")?.split('#');
    let hardware=parts.next().ok_or("missing hardware ID")?;
    let instance=parts.next().ok_or("missing instance ID")?;
    let root=hardware.get(..17).ok_or("short hardware ID")?;
    if instance.is_empty() || !instance.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'&'|b'_'|b'-'|b'.')){
        return Err("invalid USB instance ID");
    }
    Ok((hardware,instance,root))
}
pub fn valid_container(s:&str)->bool{
    let b=s.as_bytes();
    b.len()==38 && b[0]==b'{' && b[37]==b'}' &&
    b[1..37].iter().enumerate().all(|(i,c)|if [8,13,18,23].contains(&i){*c==b'-'}else{c.is_ascii_hexdigit()}) &&
    b[1..37].iter().any(|c|c.is_ascii_hexdigit()&&*c!=b'0')
}
pub fn select(container:&str,parents:&[(String,String)],ports:&[(String,String,String)],prefix:Option<&str>)->Result<Association,&'static str>{
    if !valid_container(container){return Err("invalid USB container ID");}
    let mut serials=parents.iter().filter(|(instance,c)|c.eq_ignore_ascii_case(container)&&!instance.contains('&'));
    let serial=serials.next().ok_or("no physical USB serial for container")?.0.trim_start_matches('0');
    if serials.next().is_some(){return Err("ambiguous physical USB serial");}
    if !(4..=128).contains(&serial.len()) || !serial.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.')){
        return Err("invalid inventory serial");
    }
    let mut matches=ports.iter().filter(|(instance,c,port)|{
        if !c.eq_ignore_ascii_case(container){return false;}
        let p=port.to_ascii_uppercase();
        let valid=p.strip_prefix("USB").map_or(false,|n|!n.is_empty()&&n.bytes().all(|b|b.is_ascii_digit()));
        valid && prefix.map_or(true,|prefix|instance.eq_ignore_ascii_case(&format!("{prefix}&{port}")))
    });
    let port=&matches.next().ok_or("no USBPRINT port for interface")?.2;
    if matches.next().is_some(){return Err("ambiguous USBPRINT port");}
    Ok(Association{inventory_serial:serial.to_owned(),container_id:container.to_owned(),port:port.to_owned()})
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn match_and_reject_ambiguity(){
        let p=r"\\?\USB#VID_04B8&PID_08D1&MI_01#7&1234&0&0001#{28d78fad-5a12-11d1-ae5b-0000f803a8c2}";
        assert_eq!(interface_parts(p).unwrap(),("VID_04B8&PID_08D1&MI_01","7&1234&0&0001","VID_04B8&PID_08D1"));
        let c="{12345678-1234-1234-1234-123456789abc}";
        let mut parents=vec![("0041424344".into(),c.into()),("7&1234&0&0001".into(),c.into())];
        let mut ports=vec![("8&4567&0&USB001".into(),c.into(),"USB001".into())];
        let a=select(c,&parents,&ports,Some("8&4567&0")).unwrap();
        assert_eq!(a.inventory_serial,"41424344");
        assert_eq!(a.port,"USB001");
        assert!(select(c,&parents,&ports,Some("wrong")).is_err());
        ports.push(("8&9999&0&USB002".into(),c.into(),"USB002".into()));
        assert!(select(c,&parents,&ports,None).is_err());
        assert!(select(c,&parents,&ports,Some("8&4567&0")).is_ok());
        parents.push(("OTHER123".into(),c.into()));
        assert!(select(c,&parents,&ports,Some("8&4567&0")).is_err());
        assert!(select("{00000000-0000-0000-0000-000000000000}",&[],&[],None).is_err());
    }
}
