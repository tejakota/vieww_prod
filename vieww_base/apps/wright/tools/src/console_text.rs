//! Text from a Windows console program, whatever encoding it chose.
//!
//! `wsl.exe` writes its own messages ("…has no installed distributions",
//! the install hints) as UTF-16LE, while the Linux programs it runs write
//! UTF-8. Read as UTF-8, UTF-16 comes out as `W i n d o w s   S u b …`:
//! readable by nobody, in exactly the message that says what to fix.
//! Wright asks for UTF-8 (`WSL_UTF8=1`, honoured by current WSL) and
//! reads either, because older WSL ignores the request.

/// `bytes` as text: UTF-16LE when it is plainly that (a byte-order mark,
/// or the zero high bytes of mostly-ASCII UTF-16), UTF-8 otherwise.
pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16le(rest);
    }
    if looks_utf16le(bytes) {
        return utf16le(bytes);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Mostly-ASCII UTF-16LE: every other byte (the high one) is zero, and
/// the low ones are not. UTF-8 text never has that pattern (it has no
/// zero bytes at all), so two thirds of the pairs is plenty of evidence.
fn looks_utf16le(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    let pairs = bytes.len() / 2;
    let ascii = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|[lo, hi]| *hi == 0 && *lo != 0)
        .count();
    ascii * 3 >= pairs * 2
}

fn utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .collect();
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn wsls_own_utf16_messages_read_as_words() {
        let msg = "Windows Subsystem for Linux has no installed distributions.\r\n";
        assert_eq!(decode(&le(msg)), msg);
        let mut bom = vec![0xFF, 0xFE];
        bom.extend(le("Fehler: Zugriff verweigert — ü"));
        assert_eq!(decode(&bom), "Fehler: Zugriff verweigert — ü");
    }

    #[test]
    fn utf8_from_linux_is_left_alone() {
        for s in ["/home/ana/project\n", "naïve café — ok", "", "ok", "a\0b"] {
            assert_eq!(decode(s.as_bytes()), s, "{s:?}");
        }
        // Binary-ish output with a few zeros is not taken for UTF-16.
        let bytes = b"PNG\x00\x01binary\x00data here";
        assert_eq!(decode(bytes), String::from_utf8_lossy(bytes));
    }
}
