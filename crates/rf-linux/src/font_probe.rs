//! rf-win's `font_probe`: whether a file is a font Windows' DirectWrite takes, and how many faces it holds, before the viewer draws
//! it. On Linux the viewer's text engine reads the file itself; here only the container is checked: a font collection says how many
//! faces it has, a single font is one, anything else is no font.

pub fn probe(data: &[u8], _texts: &[&str], _sizes: &[f32]) -> anyhow::Result<u32> {
    let tag = data.get(0..4).ok_or_else(|| anyhow::anyhow!("not a font"))?;
    match tag {
        b"ttcf" => {
            let n = data.get(8..12).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| anyhow::anyhow!("a broken font collection"))?;
            // (each face is named by a four-byte offset after the count: a count the file cannot hold is a broken file)
            anyhow::ensure!(n > 0 && (n as usize).saturating_mul(4).saturating_add(12) <= data.len(), "a broken font collection");
            Ok(n)
        }
        [0, 1, 0, 0] | b"OTTO" | b"true" | b"typ1" => Ok(1),
        _ => anyhow::bail!("not a font"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_says_its_faces_and_anything_else_is_refused() {
        assert_eq!(probe(&[0, 1, 0, 0, 0, 0], &[], &[]).unwrap(), 1);
        assert_eq!(probe(b"OTTO....", &[], &[]).unwrap(), 1);
        let mut ttc = b"ttcf\0\x01\0\0\0\0\0\x02".to_vec();
        ttc.extend_from_slice(&[0; 8]);
        assert_eq!(probe(&ttc, &[], &[]).unwrap(), 2);
        assert!(probe(b"ttcf\0\x01\0\0\xff\xff\xff\xff", &[], &[]).is_err(), "a count the file cannot hold");
        assert!(probe(b"PK\x03\x04", &[], &[]).is_err());
        assert!(probe(b"", &[], &[]).is_err());
    }
}
