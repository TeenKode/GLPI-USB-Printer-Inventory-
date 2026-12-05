#[derive(Debug, PartialEq, Eq)]
pub struct EpsonStatus {
    pub paper_slots: Vec<Option<u32>>,
    pub serial: Option<String>,
    pub semantics_verified: bool,
}

/// Candidate interpretation for the observed 32-byte layout only.
/// Do not promote to normalized counters before simultaneous hardware comparison.
pub fn candidate_impressions(status:&EpsonStatus)->Option<(u32,u32,u32)>{
    if status.paper_slots.len()!=8{return None;}
    let color=status.paper_slots[2]?;
    let mono=status.paper_slots[3]?;
    Some((color.checked_add(mono)?,color,mono))
}
pub fn parse_st2(data: &[u8]) -> Result<EpsonStatus, &'static str> {
    if data.len() < 12 || &data[..10] != b"@BDC ST2\r\n" {
        return Err("invalid ST2 header");
    }
    if usize::from(u16::from_le_bytes([data[10], data[11]])) != data.len() - 12 {
        return Err("invalid ST2 length");
    }
    let mut paper_slots = None;
    let mut serial = None;
    let mut rest = &data[12..];
    while !rest.is_empty() {
        if rest.len() < 2 {
            return Err("truncated TLV header");
        }
        let (tag, n) = (rest[0], usize::from(rest[1]));
        rest = &rest[2..];
        if n > rest.len() {
            return Err("truncated TLV value");
        }
        let (value, next) = rest.split_at(n);
        match tag {
            0x36 => {
                if paper_slots.is_some() || !matches!(n, 20 | 32) {
                    return Err("invalid or duplicate paper layout");
                }
                paper_slots = Some(value.chunks_exact(4).map(|b| {
                    let raw = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    (raw != u32::MAX).then_some(raw)
                }).collect());
            }
            0x40 => {
                if serial.is_some() || n == 0 || n > 64
                    || !value.iter().all(|&b| (0x20..=0x7e).contains(&b)) {
                    return Err("invalid or duplicate serial");
                }
                serial = Some(String::from_utf8(value.to_vec()).map_err(|_| "invalid serial")?);
            }
            _ => {}
        }
        rest = next;
    }
    Ok(EpsonStatus {
        paper_slots: paper_slots.ok_or("missing paper count")?,
        serial,
        semantics_verified: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(body: &[u8]) -> Vec<u8> {
        let mut data = b"@BDC ST2\r\n".to_vec();
        data.extend_from_slice(&(body.len() as u16).to_le_bytes());
        data.extend_from_slice(body);
        data
    }
    fn physical_body() -> Vec<u8> {
        let mut body = vec![0x36, 32];
        for value in [u32::MAX, u32::MAX, 44962, 21429, 310, u32::MAX, 525, 0] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        body.extend_from_slice(b"\x40\x04TEST");
        body
    }
    #[test]
    fn physical_l364() {
        let s = parse_st2(&frame(&physical_body())).unwrap();
        assert_eq!(s.paper_slots, vec![None,None,Some(44962),Some(21429),Some(310),None,Some(525),Some(0)]);
        assert_eq!(s.serial.as_deref(), Some("TEST"));
        assert!(!s.semantics_verified);
        assert_eq!(candidate_impressions(&s),Some((66391,44962,21429)));
    }
    #[test]
    fn standard_layout() {
        let mut body = physical_body()[..22].to_vec();
        body[1] = 20;
        assert_eq!(parse_st2(&frame(&body)).unwrap().paper_slots.len(), 5);
    }
    #[test]
    fn malformed_inputs() {
        for body in [vec![], vec![0x36], vec![0x36,32,0], vec![0x36,0]] {
            assert!(parse_st2(&frame(&body)).is_err());
        }
        let mut body = physical_body();
        body.extend_from_slice(&physical_body());
        assert!(parse_st2(&frame(&body)).is_err());
        let mut bad_serial = physical_body();
        *bad_serial.last_mut().unwrap() = 0;
        assert!(parse_st2(&frame(&bad_serial)).is_err());
        let packet = frame(&physical_body());
        for n in 0..packet.len() {
            assert!(parse_st2(&packet[..n]).is_err());
        }
        let mut bad_header = packet;
        bad_header[0] = 0;
        assert!(parse_st2(&bad_header).is_err());
    }
}
