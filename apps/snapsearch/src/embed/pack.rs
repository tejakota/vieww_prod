//! Reading model weights: the `safetensors` container, f32 or f16.
//!
//! The format is eight bytes of little-endian header length, a JSON header
//! naming each tensor's dtype, shape and byte range, then the raw bytes. That
//! is all of it, so this reads it directly instead of pulling a tensor
//! library in for the purpose.
//!
//! The bytes are *borrowed*, not copied: on a phone the pack is part of the
//! binary (`include_bytes!`), the OS pages it in from disk on demand, and a
//! tensor that is never touched never costs memory.

use std::collections::HashMap;
use std::sync::Arc;

use vieww::foundation::json::Json;

use super::f16::f16_to_f32;

/// Where a pack's bytes live.
#[derive(Clone)]
pub enum Bytes {
    /// Compiled into the binary.
    Static(&'static [u8]),
    /// Read from a file.
    Owned(Arc<Vec<u8>>),
}

impl Bytes {
    fn get(&self) -> &[u8] {
        match self {
            Self::Static(b) => b,
            Self::Owned(b) => b,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DType {
    F16,
    F32,
}

#[derive(Debug, Clone)]
struct Entry {
    dtype: DType,
    shape: Vec<usize>,
    start: usize,
    end: usize,
}

/// A tensor's values, either decoded into memory or left in the pack.
///
/// `Packed` is the low-memory mode: the values stay as f16 in the binary and
/// are widened into a scratch buffer each time they are used. It costs a
/// little time per use and no resident memory, which is the right trade on a
/// phone with 2–3 GB.
#[derive(Clone)]
pub enum Weights {
    Owned(Arc<Vec<f32>>),
    Packed { pack: Arc<Pack>, name: Arc<str> },
}

impl Weights {
    /// Run `f` over the values.
    pub fn with<R>(&self, scratch: &mut Vec<f32>, f: impl FnOnce(&[f32]) -> R) -> R {
        match self {
            Self::Owned(v) => f(v),
            Self::Packed { pack, name } => {
                scratch.clear();
                // Present by construction: `Pack::weights` checked the name.
                let _ = pack.read_into(name, scratch);
                f(scratch)
            }
        }
    }
}

/// An opened weight file.
pub struct Pack {
    bytes: Bytes,
    data_start: usize,
    tensors: HashMap<String, Entry>,
    /// The header's `__metadata__` strings.
    pub meta: HashMap<String, String>,
}

impl std::fmt::Debug for Pack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pack").field("tensors", &self.tensors.len()).finish()
    }
}

impl Pack {
    /// Parse the header. Nothing else is read until a tensor is asked for.
    pub fn open(bytes: Bytes) -> Result<Self, String> {
        let raw = bytes.get();
        if raw.len() < 8 {
            return Err("the weight file is shorter than its own header".into());
        }
        let len = u64::from_le_bytes(raw[..8].try_into().unwrap_or([0; 8])) as usize;
        let data_start = 8usize
            .checked_add(len)
            .filter(|end| *end <= raw.len())
            .ok_or("the weight file's header runs past its end")?;
        let header = std::str::from_utf8(&raw[8..data_start])
            .map_err(|_| "the weight file's header is not text")?;
        let json = Json::parse(header).map_err(|e| format!("the weight header: {e:?}"))?;
        let fields = json.as_object().ok_or("the weight header is not an object")?;

        let mut tensors = HashMap::new();
        let mut meta = HashMap::new();
        for (name, value) in fields {
            if name == "__metadata__" {
                for (k, v) in value.as_object().unwrap_or(&[]) {
                    if let Some(s) = v.as_str() {
                        meta.insert(k.clone(), s.to_string());
                    }
                }
                continue;
            }
            let dtype = match value.get("dtype").and_then(Json::as_str) {
                Some("F32") => DType::F32,
                Some("F16") => DType::F16,
                // Index buffers (`position_ids`) and the like: not weights.
                _ => continue,
            };
            let shape: Vec<usize> = value
                .get("shape")
                .and_then(Json::as_array)
                .map(|dims| dims.iter().filter_map(Json::as_usize).collect())
                .unwrap_or_default();
            let offsets = value.get("data_offsets").and_then(Json::as_array);
            let (Some(start), Some(end)) = (
                offsets.and_then(|o| o.first()).and_then(Json::as_usize),
                offsets.and_then(|o| o.get(1)).and_then(Json::as_usize),
            ) else {
                return Err(format!("tensor {name} has no byte range"));
            };
            let width = if dtype == DType::F16 { 2 } else { 4 };
            let count: usize = shape.iter().product();
            if end < start || end - start != count * width || data_start + end > raw.len() {
                return Err(format!("tensor {name} does not fit its byte range"));
            }
            tensors.insert(name.clone(), Entry { dtype, shape, start, end });
        }
        Ok(Self { bytes, data_start, tensors, meta })
    }

    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        self.tensors.contains_key(name)
    }

    /// A tensor's shape.
    pub fn shape(&self, name: &str) -> Result<&[usize], String> {
        self.tensors
            .get(name)
            .map(|e| e.shape.as_slice())
            .ok_or_else(|| format!("the model has no tensor named {name}"))
    }

    fn raw(&self, entry: &Entry) -> &[u8] {
        &self.bytes.get()[self.data_start + entry.start..self.data_start + entry.end]
    }

    /// Append a tensor's values, widened to f32.
    pub fn read_into(&self, name: &str, out: &mut Vec<f32>) -> Result<(), String> {
        let entry = self
            .tensors
            .get(name)
            .ok_or_else(|| format!("the model has no tensor named {name}"))?;
        decode(entry.dtype, self.raw(entry), out);
        Ok(())
    }

    /// A tensor, decoded.
    pub fn read(&self, name: &str) -> Result<Vec<f32>, String> {
        let mut out = Vec::new();
        self.read_into(name, &mut out)?;
        Ok(out)
    }

    /// Rows `row..row + 1` of a two-dimensional tensor — how the text tower
    /// looks a token up without ever decoding the whole 49k-row table.
    pub fn read_row(&self, name: &str, row: usize, out: &mut Vec<f32>) -> Result<(), String> {
        let entry = self
            .tensors
            .get(name)
            .ok_or_else(|| format!("the model has no tensor named {name}"))?;
        let [rows, cols] = entry.shape[..] else {
            return Err(format!("{name} is not a table"));
        };
        if row >= rows {
            return Err(format!("{name} has no row {row}"));
        }
        let width = if entry.dtype == DType::F16 { 2 } else { 4 };
        let raw = self.raw(entry);
        decode(entry.dtype, &raw[row * cols * width..(row + 1) * cols * width], out);
        Ok(())
    }

    /// A tensor as [`Weights`]: decoded now, or left packed when `lean`.
    pub fn weights(self: &Arc<Self>, name: &str, lean: bool) -> Result<Weights, String> {
        if !self.has(name) {
            return Err(format!("the model has no tensor named {name}"));
        }
        if lean {
            Ok(Weights::Packed { pack: self.clone(), name: name.into() })
        } else {
            Ok(Weights::Owned(Arc::new(self.read(name)?)))
        }
    }
}

fn decode(dtype: DType, raw: &[u8], out: &mut Vec<f32>) {
    match dtype {
        DType::F32 => out.extend(
            raw.chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        ),
        DType::F16 => out.extend(
            raw.chunks_exact(2)
                .map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]]))),
        ),
    }
}

/// Serialise tensors into the container. Used by tests and by the wiring
/// model; `half` stores f16.
#[must_use]
pub fn write(tensors: &[(String, Vec<usize>, Vec<f32>)], meta: &[(&str, &str)], half: bool) -> Vec<u8> {
    let mut data = Vec::new();
    let mut fields: Vec<(String, Json)> = Vec::new();
    fields.push((
        "__metadata__".to_string(),
        Json::object(meta.iter().map(|(k, v)| ((*k).to_string(), Json::String((*v).to_string())))),
    ));
    for (name, shape, values) in tensors {
        let start = data.len();
        for v in values {
            if half {
                data.extend_from_slice(&super::f16::f32_to_f16(*v).to_le_bytes());
            } else {
                data.extend_from_slice(&v.to_le_bytes());
            }
        }
        fields.push((
            name.clone(),
            Json::object([
                ("dtype", Json::String(if half { "F16" } else { "F32" }.into())),
                ("shape", Json::numbers(shape.iter().map(|d| *d as f64))),
                ("data_offsets", Json::numbers([start as f64, data.len() as f64])),
            ]),
        ));
    }
    let header = Json::object(fields).pretty();
    let mut out = (header.len() as u64).to_le_bytes().to_vec();
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(&data);
    out
}

#[cfg(test)]
mod tests {
    use super::super::f16::{f16_to_f32, f32_to_f16};
    use super::*;

    #[test]
    fn half_floats_round_trip_every_bit_pattern() {
        for bits in 0..=u16::MAX {
            let wide = f16_to_f32(bits);
            if wide.is_nan() {
                assert!(f16_to_f32(f32_to_f16(wide)).is_nan());
            } else {
                assert_eq!(f32_to_f16(wide), bits, "{bits:#06x} → {wide}");
            }
        }
    }

    #[test]
    fn narrowing_rounds_to_the_nearest_half() {
        assert_eq!(f16_to_f32(f32_to_f16(1.0)), 1.0);
        assert_eq!(f16_to_f32(f32_to_f16(-0.5)), -0.5);
        assert!((f16_to_f32(f32_to_f16(0.1)) - 0.1).abs() < 1e-4);
        assert_eq!(f16_to_f32(f32_to_f16(1e9)), f32::INFINITY);
        assert_eq!(f16_to_f32(f32_to_f16(1e-12)), 0.0);
    }

    #[test]
    fn a_pack_reads_back_what_was_written_in_both_precisions() {
        let tensors = vec![
            ("a".to_string(), vec![2, 3], vec![0.5, -1.0, 2.0, 4.0, 8.0, -16.0]),
            ("b".to_string(), vec![2], vec![1.5, 3.0]),
        ];
        for half in [false, true] {
            let pack = Pack::open(Bytes::Owned(Arc::new(write(&tensors, &[("k", "v")], half)))).unwrap();
            assert_eq!(pack.shape("a").unwrap(), &[2, 3]);
            assert_eq!(pack.read("a").unwrap(), tensors[0].2);
            assert_eq!(pack.read("b").unwrap(), tensors[1].2);
            let mut row = Vec::new();
            pack.read_row("a", 1, &mut row).unwrap();
            assert_eq!(row, [4.0, 8.0, -16.0]);
            assert_eq!(pack.meta.get("k").map(String::as_str), Some("v"));
        }
    }

    #[test]
    fn a_truncated_file_is_refused_not_read_out_of_bounds() {
        let tensors = vec![("a".to_string(), vec![4], vec![1.0, 2.0, 3.0, 4.0])];
        let mut bytes = write(&tensors, &[], false);
        bytes.truncate(bytes.len() - 3);
        assert!(Pack::open(Bytes::Owned(Arc::new(bytes))).is_err());
        assert!(Pack::open(Bytes::Static(&[1, 2, 3])).is_err());
    }
}
