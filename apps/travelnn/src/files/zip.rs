//! As much of ZIP as an Excel file needs: a named member, stored or deflated.

use super::Trouble;

pub struct Zip<'a> {
    bytes: &'a [u8],
    /// Name, method, packed size, unpacked size, where its header is.
    members: Vec<(String, u16, usize, usize, usize)>,
}

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16_at(b, at)? | u16_at(b, at + 2)? << 16)
}

impl<'a> Zip<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Trouble> {
        Self::read(bytes).ok_or(Trouble::Damaged)
    }

    fn read(bytes: &'a [u8]) -> Option<Self> {
        // The directory is found from the end, where a comment may follow it.
        let end = bytes.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (count, mut at) = (u16_at(bytes, end + 10)?, u32_at(bytes, end + 16)?);
        let mut members = Vec::new();
        for _ in 0..count {
            if bytes.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }
            let (name, extra, comment) = (u16_at(bytes, at + 28)?, u16_at(bytes, at + 30)?, u16_at(bytes, at + 32)?);
            let called = String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name)?).replace('\\', "/");
            members.push((called, u16::try_from(u16_at(bytes, at + 10)?).ok()?, u32_at(bytes, at + 20)?, u32_at(bytes, at + 24)?, u32_at(bytes, at + 42)?));
            at += 46 + name + extra + comment;
        }
        Some(Self { bytes, members })
    }

    pub fn has(&self, name: &str) -> bool {
        self.members.iter().any(|m| m.0.eq_ignore_ascii_case(name))
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let (_, method, packed, unpacked, at) = self.members.iter().find(|m| m.0.eq_ignore_ascii_case(name))?;
        // No sheet of holidays is this large: it is something else, or a trap.
        if *unpacked > 64 * 1024 * 1024 {
            return None;
        }
        let start = at + 30 + u16_at(self.bytes, at + 26)? + u16_at(self.bytes, at + 28)?;
        let data = self.bytes.get(start..start.checked_add(*packed)?)?;
        let plain = match method {
            0 => data.to_vec(),
            8 => vieww_image::codec::deflate::inflate(data).ok()?,
            _ => return None,
        };
        Some(String::from_utf8_lossy(&plain).into_owned())
    }
}
