//! CLIP's tokenizer: lower-cased byte-pair encoding over 49,408 tokens.
//!
//! Every CLIP-family model — OpenAI's, OpenCLIP's, TinyCLIP's — is trained
//! against this exact vocabulary, so it is built here from the published
//! merge list (`assets/clip_bpe_merges.txt`, from the MIT-licensed
//! `openai/CLIP` repository) the same way the reference implementation builds
//! it. That keeps a 2 MB regex-and-JSON tokenizer stack, and its C
//! dependency, out of a phone binary.

use std::collections::HashMap;

const MERGES: &str = include_str!("../../assets/clip_bpe_merges.txt");

/// `<|startoftext|>`.
pub const START: u32 = 49406;
/// `<|endoftext|>`.
pub const END: u32 = 49407;

/// The tokenizer. Built once; see [`shared`].
pub struct Bpe {
    ids: HashMap<String, u32>,
    ranks: HashMap<(String, String), u32>,
    /// How each byte is spelled inside the vocabulary.
    byte: [char; 256],
}

/// The reference `bytes_to_unicode`: printable bytes stand for themselves,
/// the rest are moved up past U+0100 so no token contains whitespace or a
/// control character. Returned in vocabulary order.
fn byte_alphabet() -> (Vec<u8>, [char; 256]) {
    let mut order: Vec<u8> = (b'!'..=b'~').chain(0xa1..=0xac).chain(0xae..=0xff).collect();
    let mut spelled = ['\0'; 256];
    for b in &order {
        spelled[*b as usize] = char::from(*b);
    }
    let mut n = 0u32;
    for b in 0..=255u8 {
        if spelled[b as usize] == '\0' {
            spelled[b as usize] = char::from_u32(256 + n).unwrap_or(' ');
            order.push(b);
            n += 1;
        }
    }
    (order, spelled)
}

impl Bpe {
    fn new() -> Self {
        let (order, byte) = byte_alphabet();
        let mut vocab: Vec<String> = order.iter().map(|b| byte[*b as usize].to_string()).collect();
        let with_end: Vec<String> = vocab.iter().map(|t| format!("{t}</w>")).collect();
        vocab.extend(with_end);

        let mut ranks = HashMap::new();
        for (rank, line) in MERGES.lines().enumerate() {
            let Some((a, b)) = line.split_once(' ') else { continue };
            vocab.push(format!("{a}{b}"));
            ranks.insert((a.to_string(), b.to_string()), rank as u32);
        }
        vocab.push("<|startoftext|>".into());
        vocab.push("<|endoftext|>".into());

        let ids = vocab.into_iter().enumerate().map(|(i, t)| (t, i as u32)).collect();
        Self { ids, ranks, byte }
    }

    /// One word → its merged pieces.
    fn merge(&self, word: &str) -> Vec<String> {
        let mut parts: Vec<String> = word
            .bytes()
            .map(|b| self.byte[b as usize].to_string())
            .collect();
        if let Some(last) = parts.last_mut() {
            last.push_str("</w>");
        }
        loop {
            let best = parts
                .windows(2)
                .enumerate()
                .filter_map(|(i, pair)| {
                    self.ranks
                        .get(&(pair[0].clone(), pair[1].clone()))
                        .map(|rank| (*rank, i))
                })
                .min();
            let Some((rank, _)) = best else { break };
            // Merge every occurrence of the winning pair, left to right.
            let mut merged = Vec::with_capacity(parts.len());
            let mut i = 0;
            while i < parts.len() {
                if i + 1 < parts.len()
                    && self.ranks.get(&(parts[i].clone(), parts[i + 1].clone())) == Some(&rank)
                {
                    merged.push(format!("{}{}", parts[i], parts[i + 1]));
                    i += 2;
                } else {
                    merged.push(parts[i].clone());
                    i += 1;
                }
            }
            parts = merged;
        }
        parts
    }

    /// Text → token ids, with the start and end markers, at most `context`
    /// long (the end marker always survives truncation).
    #[must_use]
    pub fn encode(&self, text: &str, context: usize) -> Vec<u32> {
        let lowered = text.to_lowercase();
        let mut ids = vec![START];
        for word in words(&lowered) {
            for piece in self.merge(word) {
                if let Some(id) = self.ids.get(&piece) {
                    ids.push(*id);
                }
            }
        }
        ids.truncate(context.max(2) - 1);
        ids.push(END);
        ids
    }
}

/// The reference pattern, as a scanner:
/// `'s|'t|'re|'ve|'m|'ll|'d|[\p{L}]+|[\p{N}]|[^\s\p{L}\p{N}]+`.
fn words(text: &str) -> Vec<&str> {
    const CONTRACTIONS: [&str; 7] = ["'s", "'t", "'re", "'ve", "'m", "'ll", "'d"];
    let mut out = Vec::new();
    let mut rest = text;
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else { break };
        let len = if let Some(c) = CONTRACTIONS.iter().find(|c| rest.starts_with(**c)) {
            c.len()
        } else if first.is_alphabetic() {
            rest.find(|c: char| !c.is_alphabetic()).unwrap_or(rest.len())
        } else if first.is_numeric() {
            first.len_utf8()
        } else {
            rest.find(|c: char| c.is_whitespace() || c.is_alphabetic() || c.is_numeric())
                .unwrap_or(rest.len())
        };
        out.push(&rest[..len]);
        rest = &rest[len..];
    }
    out
}

/// The process-wide tokenizer. Building it parses ~49k merges (a few
/// milliseconds), so it is done once, on whichever thread asks first.
pub fn shared() -> &'static Bpe {
    static BPE: std::sync::OnceLock<Bpe> = std::sync::OnceLock::new();
    BPE.get_or_init(Bpe::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vocabulary_is_clips_49408_tokens() {
        let bpe = shared();
        assert_eq!(bpe.ids.len(), 49408);
        assert_eq!(bpe.ids["<|startoftext|>"], START);
        assert_eq!(bpe.ids["<|endoftext|>"], END);
        assert_eq!(bpe.ids["!"], 0);
        assert_eq!(bpe.ids["a</w>"], 320);
    }

    /// The ids every CLIP implementation produces for these phrases. If these
    /// drift, the text tower is being fed tokens it was never trained on and
    /// search quietly returns noise.
    #[test]
    fn known_phrases_encode_to_the_reference_ids() {
        let bpe = shared();
        assert_eq!(
            bpe.encode("a photo of a cat", 77),
            [START, 320, 1125, 539, 320, 2368, END]
        );
        assert_eq!(bpe.encode("Hello  World", 77), [START, 3306, 1002, END]);
        assert_eq!(bpe.encode("a diagram", 77), [START, 320, 22697, END]);
    }

    #[test]
    fn punctuation_digits_and_contractions_split_like_the_reference() {
        assert_eq!(words("it's 42 dogs!!"), ["it", "'s", "4", "2", "dogs", "!!"]);
        assert_eq!(words("  café-au-lait "), ["café", "-", "au", "-", "lait"]);
    }

    #[test]
    fn a_long_prompt_is_cut_to_the_context_and_still_ends() {
        let ids = shared().encode(&"sunset ".repeat(200), 77);
        assert_eq!(ids.len(), 77);
        assert_eq!(ids[0], START);
        assert_eq!(ids[76], END);
    }

    #[test]
    fn emoji_and_other_scripts_tokenize_without_panicking() {
        let ids = shared().encode("日本の桜 🌸", 77);
        assert!(ids.len() > 2);
    }
}
