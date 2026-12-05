//! Pure packet framing; native USB I/O is intentionally not enabled yet.
pub const EJL_INIT: &[u8] = b"\0\0\0\x1b\x01@EJL 1284.4\n@EJL\n@EJL\n";
pub const MAX_FRAME: usize = 16384;

#[derive(Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    pub source: u8,
    pub destination: u8,
    pub credit: u8,
    pub control: u8,
    pub payload: &'a [u8],
}
pub fn encode(source: u8, destination: u8, credit: u8, control: u8, payload: &[u8]) -> Result<Vec<u8>, &'static str> {
    let len = payload.len().checked_add(6).ok_or("overflow")?;
    if !(7..=MAX_FRAME).contains(&len) { return Err("invalid D4 length"); }
    let mut b = vec![source, destination];
    b.extend_from_slice(&(len as u16).to_be_bytes());
    b.extend_from_slice(&[credit, control]);
    b.extend_from_slice(payload);
    Ok(b)
}
pub fn decode(bytes: &[u8]) -> Result<Frame<'_>, &'static str> {
    if bytes.len() < 7 { return Err("short D4 frame"); }
    let n = usize::from(u16::from_be_bytes([bytes[2], bytes[3]]));
    if n != bytes.len() || n > MAX_FRAME { return Err("invalid D4 length"); }
    Ok(Frame { source: bytes[0], destination: bytes[1], credit: bytes[4], control: bytes[5], payload: &bytes[6..] })
}
pub fn control_command(op: u8, args: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut payload = vec![op];
    payload.extend_from_slice(args);
    encode(0,0,1,0,&payload)
}
pub fn control_reply(bytes: &[u8], op: u8) -> Result<&[u8], &'static str> {
    let frame = decode(bytes)?;
    if frame.source != 0 || frame.destination != 0 || frame.payload.len() < 2
        || frame.payload[0] != (op | 0x80) || frame.payload[1] != 0 {
        return Err("unexpected D4 control response");
    }
    Ok(&frame.payload[2..])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observed_packets() {
        assert_eq!(control_command(0,&[0x10]).unwrap(),vec![0,0,0,8,1,0,0,0x10]);
        let mut request=vec![0,0,0,17,1,0,9]; request.extend_from_slice(b"EPSON-CTRL");
        assert_eq!(control_command(9,b"EPSON-CTRL").unwrap(),request);
        let mut response=vec![0,0,0,19,1,0,0x89,0,2]; response.extend_from_slice(b"EPSON-CTRL");
        assert_eq!(control_reply(&response,9).unwrap(), b"\x02EPSON-CTRL");
        assert_eq!(encode(2,2,0,2,b"st\x01\0\x01").unwrap(),vec![2,2,0,11,0,2,0x73,0x74,1,0,1]);
        assert!(control_reply(&response,8).is_err());
        response[7]=1;
        assert!(control_reply(&response,9).is_err());
        assert!(decode(&[0,0,0,9,1,0,0]).is_err());
        assert!(encode(0,0,0,0,&[]).is_err());
    }
}
