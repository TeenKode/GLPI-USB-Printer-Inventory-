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
    fn multisz() {
        assert!(split_multisz(&[0]).unwrap().is_empty());
        assert_eq!(split_multisz(&[65,0,66,67,0,0]).unwrap(),vec![&[65u16][..],&[66u16,67][..]]);
        for data in [&[][..],&[65][..],&[65,0][..],&[0,65,0][..]] {
            assert!(split_multisz(data).is_err());
        }
    }
}
