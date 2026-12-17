//! `.3` version 2 — one post's 3D media in one file.
//!
//! ```text
//! magic   "3D3\x02"           4 bytes
//! count   u32 LE              number of sections
//! section × count:
//!   tag   4 ASCII bytes       META MESH ATLS POST LOOP ENVM ENVA
//!   len   u64 LE
//!   crc   u32 LE              CRC-32 (IEEE) of the body
//!   body  len bytes
//! ```
//!
//! * `META` — UTF-8 `key=value` lines: capture mode, depth source (a
//!   `synthetic-test` model says so forever), frames fused, coverage,
//!   voxel size, the home view.
//! * `MESH` — zstd: the *indexed* mesh (shared positions and normals) plus
//!   one atlas coordinate per triangle corner. Positions are f32 (exact);
//!   normals i16×3; atlas coordinates u16×2 (1/65535 — finer than a texel
//!   of a 16k atlas). The viewer expands it to per-corner vertices.
//! * `ATLS` — the texture atlas, JPEG.
//! * `POST` — a still for grids and notifications, JPEG.
//! * `LOOP` — optional: the front loop's pose and intrinsics, its frames
//!   (JPEG each) and the model's depth from that view (u16 mm, zstd).
//! * `ENVM`, `ENVA` — optional, together: the real surroundings (floor,
//!   walls, plants) as an open mesh in the same model space, and its atlas
//!   — encoded exactly like `MESH` and `ATLS`. A reader that predates them
//!   skips unknown sections and shows the subject alone.
//!
//! Writing is deterministic: the same moment always gives the same bytes.
//! Reading rejects bad magic, unknown versions, a section whose CRC does not
//! match, truncation, and data that decodes to the wrong size — a damaged
//! file is an error, never a garbled model.

use std::collections::HashMap;
use std::io::Cursor;

use three_core::{
    CaptureMode, DepthMap, DepthSource, FrontLoop, HomeView, Intrinsics, Mat3, Moment, Pose,
    Provenance, RgbImage, TexturedMesh, Vec3,
};

pub const MAGIC: [u8; 4] = *b"3D3\x02";
pub const EXTENSION: &str = "3";
pub const MIME: &str = "model/vnd.three-moment";

const ATLAS_QUALITY: u8 = 90;
const FRAME_QUALITY: u8 = 85;
const ZSTD_LEVEL: i32 = 9;

#[derive(Debug, Clone, PartialEq)]
pub enum FormatError {
    NotAThreeFile,
    UnsupportedVersion(u8),
    Truncated,
    Corrupt(&'static str),
    BadChecksum(String),
    MissingSection(&'static str),
    Codec(String),
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatError::NotAThreeFile => write!(f, "not a .3 file"),
            FormatError::UnsupportedVersion(v) => {
                write!(f, ".3 version {v} is not supported (this reads 2)")
            }
            FormatError::Truncated => write!(f, "the file ends early"),
            FormatError::Corrupt(what) => write!(f, "damaged file: {what}"),
            FormatError::BadChecksum(tag) => {
                write!(f, "damaged file: section {tag} fails its checksum")
            }
            FormatError::MissingSection(tag) => write!(f, "damaged file: no {tag} section"),
            FormatError::Codec(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for FormatError {}

// ------------------------------------------------------------------ CRC-32

fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *v = c;
        }
        t
    });
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

// ------------------------------------------------------------- byte helpers

struct W(Vec<u8>);
impl W {
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
}

struct R<'a> {
    b: &'a [u8],
    at: usize,
}
impl<'a> R<'a> {
    fn new(b: &'a [u8]) -> Self {
        R { b, at: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], FormatError> {
        let end = self.at.checked_add(n).ok_or(FormatError::Truncated)?;
        if end > self.b.len() {
            return Err(FormatError::Truncated);
        }
        let s = &self.b[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn u16(&mut self) -> Result<u16, FormatError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().expect("2")))
    }
    fn u32(&mut self) -> Result<u32, FormatError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4")))
    }
    fn u64(&mut self) -> Result<u64, FormatError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8")))
    }
    fn f32(&mut self) -> Result<f32, FormatError> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().expect("4")))
    }
    fn i16(&mut self) -> Result<i16, FormatError> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().expect("2")))
    }
    fn bytes(&mut self) -> Result<&'a [u8], FormatError> {
        let n = self.u32()? as usize;
        self.take(n)
    }
    fn done(&self) -> bool {
        self.at == self.b.len()
    }
}

fn zstd_encode(raw: &[u8]) -> Result<Vec<u8>, FormatError> {
    zstd::stream::encode_all(Cursor::new(raw), ZSTD_LEVEL)
        .map_err(|e| FormatError::Codec(format!("zstd encode: {e}")))
}

fn zstd_decode(b: &[u8]) -> Result<Vec<u8>, FormatError> {
    zstd::stream::decode_all(b).map_err(|e| FormatError::Codec(format!("zstd decode: {e}")))
}

fn jpeg_encode(img: &RgbImage, quality: u8) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    let w = u16::try_from(img.width).map_err(|_| FormatError::Corrupt("image wider than 65535"))?;
    let h =
        u16::try_from(img.height).map_err(|_| FormatError::Corrupt("image taller than 65535"))?;
    jpeg_encoder::Encoder::new(&mut out, quality)
        .encode(&img.data, w, h, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| FormatError::Codec(format!("jpeg encode: {e}")))?;
    Ok(out)
}

fn jpeg_decode(b: &[u8], width: u32, height: u32) -> Result<RgbImage, FormatError> {
    let options = zune_jpeg::zune_core::options::DecoderOptions::default()
        .jpeg_set_out_colorspace(zune_jpeg::zune_core::colorspace::ColorSpace::RGB);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(Cursor::new(b), options);
    let data = d
        .decode()
        .map_err(|e| FormatError::Codec(format!("jpeg decode: {e}")))?;
    if data.len() != (width * height * 3) as usize {
        return Err(FormatError::Corrupt("an image decodes to the wrong size"));
    }
    Ok(RgbImage {
        width,
        height,
        data,
    })
}

fn image(w: &mut W, img: &RgbImage, q: u8) -> Result<(), FormatError> {
    w.u32(img.width);
    w.u32(img.height);
    w.bytes(&jpeg_encode(img, q)?);
    Ok(())
}

fn read_image(r: &mut R) -> Result<RgbImage, FormatError> {
    let (wd, ht) = (r.u32()?, r.u32()?);
    if wd == 0 || ht == 0 || wd > 16384 || ht > 16384 {
        return Err(FormatError::Corrupt("image size out of range"));
    }
    jpeg_decode(r.bytes()?, wd, ht)
}

fn pose(w: &mut W, p: &Pose) {
    for row in p.r.m {
        for v in row {
            w.f32(v);
        }
    }
    for v in p.t.to_array() {
        w.f32(v);
    }
}

fn read_pose(r: &mut R) -> Result<Pose, FormatError> {
    let mut m = [[0.0f32; 3]; 3];
    for row in &mut m {
        for v in row {
            *v = r.f32()?;
        }
    }
    let t = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
    let p = Pose::new(Mat3 { m }, t);
    if !t.is_finite() || (p.r.mul_mat(&p.r.transpose()).m[0][0] - 1.0).abs() > 1e-3 {
        return Err(FormatError::Corrupt("pose is not a rigid transform"));
    }
    Ok(p)
}

fn intrinsics(w: &mut W, k: &Intrinsics) {
    for v in [k.fx, k.fy, k.cx, k.cy] {
        w.f32(v);
    }
    w.u32(k.width);
    w.u32(k.height);
}

fn read_intrinsics(r: &mut R) -> Result<Intrinsics, FormatError> {
    let k = Intrinsics {
        fx: r.f32()?,
        fy: r.f32()?,
        cx: r.f32()?,
        cy: r.f32()?,
        width: r.u32()?,
        height: r.u32()?,
    };
    if !(k.fx > 0.0 && k.fy > 0.0)
        || k.width == 0
        || k.height == 0
        || k.width > 16384
        || k.height > 16384
    {
        return Err(FormatError::Corrupt("camera intrinsics out of range"));
    }
    Ok(k)
}

// ------------------------------------------------------------------- write

/// The mesh, re-indexed: shared vertices (by exact position + normal), one
/// atlas coordinate per corner.
fn mesh_body(m: &TexturedMesh) -> Result<Vec<u8>, FormatError> {
    let mut index_of: HashMap<([u32; 3], [u32; 3]), u32> = HashMap::new();
    let mut shared: Vec<([f32; 3], [f32; 3])> = Vec::new();
    let mut corners: Vec<u32> = Vec::with_capacity(m.indices.len());
    for &i in &m.indices {
        let p = m.positions[i as usize];
        let n = m.normals[i as usize];
        let key = (p.map(f32::to_bits), n.map(f32::to_bits));
        let id = *index_of.entry(key).or_insert_with(|| {
            shared.push((p, n));
            (shared.len() - 1) as u32
        });
        corners.push(id);
    }
    let mut w = W(Vec::new());
    w.u32(shared.len() as u32);
    w.u32(corners.len() as u32);
    for (p, _) in &shared {
        for v in p {
            w.f32(*v);
        }
    }
    for (_, n) in &shared {
        for v in n {
            w.i16((v.clamp(-1.0, 1.0) * 32767.0).round() as i16);
        }
    }
    for c in &corners {
        w.u32(*c);
    }
    for &i in &m.indices {
        let uv = m.uvs[i as usize];
        w.u16((uv[0].clamp(0.0, 1.0) * 65535.0).round() as u16);
        w.u16((uv[1].clamp(0.0, 1.0) * 65535.0).round() as u16);
    }
    zstd_encode(&w.0)
}

fn meta_body(m: &Moment) -> Vec<u8> {
    let p = &m.provenance;
    let h = &m.home;
    let lines = [
        "format=3/2".to_string(),
        format!("mode={}", p.mode.tag()),
        format!("depth_source={}", p.depth_source.tag()),
        format!("frames_fused={}", p.frames_fused),
        format!("coverage={:.4}", p.coverage),
        format!("voxel_size={:.5}", p.voxel_size),
        format!(
            "home={:.5},{:.5},{:.5},{:.5},{:.5},{:.5}",
            h.target.x, h.target.y, h.target.z, h.distance, h.yaw, h.pitch
        ),
    ];
    let mut s = lines.join("\n");
    s.push('\n');
    s.into_bytes()
}

fn loop_body(l: &FrontLoop) -> Result<Vec<u8>, FormatError> {
    let mut w = W(Vec::new());
    pose(&mut w, &l.pose);
    intrinsics(&mut w, &l.k);
    w.f32(l.fps);
    w.u32(l.frames.len() as u32);
    for f in &l.frames {
        image(&mut w, f, FRAME_QUALITY)?;
    }
    w.u32(l.depth.width);
    w.u32(l.depth.height);
    let mut raw = Vec::with_capacity(l.depth.depth.len() * 2);
    for d in &l.depth.depth {
        let mm = (d * 1000.0).round().clamp(0.0, 65535.0) as u16;
        raw.extend_from_slice(&mm.to_le_bytes());
    }
    w.bytes(&zstd_encode(&raw)?);
    Ok(w.0)
}

/// Serialise a moment to `.3` v2 bytes.
pub fn encode(m: &Moment) -> Result<Vec<u8>, FormatError> {
    m.mesh
        .validate()
        .map_err(|_| FormatError::Corrupt("the mesh is not valid"))?;
    let mut sections: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"META", meta_body(m)),
        (*b"MESH", mesh_body(&m.mesh)?),
        (*b"ATLS", {
            let mut w = W(Vec::new());
            image(&mut w, &m.mesh.atlas, ATLAS_QUALITY)?;
            w.0
        }),
        (*b"POST", {
            let mut w = W(Vec::new());
            image(&mut w, &m.poster, FRAME_QUALITY)?;
            w.0
        }),
    ];
    if let Some(l) = &m.front_loop {
        sections.push((*b"LOOP", loop_body(l)?));
    }
    if let Some(e) = &m.surroundings {
        e.validate()
            .map_err(|_| FormatError::Corrupt("the surroundings mesh is not valid"))?;
        sections.push((*b"ENVM", mesh_body(e)?));
        let mut w = W(Vec::new());
        image(&mut w, &e.atlas, ATLAS_QUALITY)?;
        sections.push((*b"ENVA", w.0));
    }
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&(sections.len() as u32).to_le_bytes());
    for (tag, body) in &sections {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(body.len() as u64).to_le_bytes());
        out.extend_from_slice(&crc32(body).to_le_bytes());
        out.extend_from_slice(body);
    }
    Ok(out)
}

// -------------------------------------------------------------------- read

fn parse_meta(b: &[u8]) -> Result<(Provenance, HomeView), FormatError> {
    let s = std::str::from_utf8(b).map_err(|_| FormatError::Corrupt("META is not UTF-8"))?;
    let kv: HashMap<&str, &str> = s.lines().filter_map(|l| l.split_once('=')).collect();
    let get = |k: &'static str| {
        kv.get(k)
            .copied()
            .ok_or(FormatError::Corrupt("META lacks a field"))
    };
    let num = |k: &'static str| -> Result<f32, FormatError> {
        get(k)?
            .parse::<f32>()
            .map_err(|_| FormatError::Corrupt("META field is not a number"))
    };
    let mode =
        CaptureMode::from_tag(get("mode")?).ok_or(FormatError::Corrupt("unknown capture mode"))?;
    let depth_source = DepthSource::from_tag(get("depth_source")?)
        .ok_or(FormatError::Corrupt("unknown depth source"))?;
    let h: Vec<f32> = get("home")?
        .split(',')
        .map(|v| {
            v.parse::<f32>()
                .map_err(|_| FormatError::Corrupt("home view"))
        })
        .collect::<Result<_, _>>()?;
    if h.len() != 6 || h.iter().any(|v| !v.is_finite()) || h[3] <= 0.0 {
        return Err(FormatError::Corrupt("home view"));
    }
    Ok((
        Provenance {
            mode,
            depth_source,
            frames_fused: num("frames_fused")? as u32,
            coverage: num("coverage")?.clamp(0.0, 1.0),
            voxel_size: num("voxel_size")?,
        },
        HomeView {
            target: Vec3::new(h[0], h[1], h[2]),
            distance: h[3],
            yaw: h[4],
            pitch: h[5],
        },
    ))
}

fn parse_mesh(b: &[u8], atlas: RgbImage) -> Result<TexturedMesh, FormatError> {
    let raw = zstd_decode(b)?;
    let mut r = R::new(&raw);
    let nv = r.u32()? as usize;
    let nc = r.u32()? as usize;
    if !nc.is_multiple_of(3) || nv > 50_000_000 || nc > 150_000_000 {
        return Err(FormatError::Corrupt("mesh counts"));
    }
    let mut pos = Vec::with_capacity(nv);
    for _ in 0..nv {
        let p = [r.f32()?, r.f32()?, r.f32()?];
        if !p.iter().all(|v| v.is_finite()) {
            return Err(FormatError::Corrupt("non-finite position"));
        }
        pos.push(p);
    }
    let mut nrm = Vec::with_capacity(nv);
    for _ in 0..nv {
        let n = Vec3::new(r.i16()? as f32, r.i16()? as f32, r.i16()? as f32) / 32767.0;
        nrm.push(n.normalized().to_array());
    }
    let mut corners = Vec::with_capacity(nc);
    for _ in 0..nc {
        let c = r.u32()? as usize;
        if c >= nv {
            return Err(FormatError::Corrupt("mesh index out of range"));
        }
        corners.push(c);
    }
    let mut m = TexturedMesh {
        positions: Vec::with_capacity(nc),
        normals: Vec::with_capacity(nc),
        uvs: Vec::with_capacity(nc),
        indices: (0..nc as u32).collect(),
        atlas,
    };
    for &c in &corners {
        m.positions.push(pos[c]);
        m.normals.push(nrm[c]);
        m.uvs
            .push([r.u16()? as f32 / 65535.0, r.u16()? as f32 / 65535.0]);
    }
    if !r.done() {
        return Err(FormatError::Corrupt("trailing bytes in MESH"));
    }
    Ok(m)
}

fn parse_loop(b: &[u8]) -> Result<FrontLoop, FormatError> {
    let mut r = R::new(b);
    let pose = read_pose(&mut r)?;
    let k = read_intrinsics(&mut r)?;
    let fps = r.f32()?;
    if !(fps > 0.0 && fps < 240.0) {
        return Err(FormatError::Corrupt("loop frame rate"));
    }
    let n = r.u32()? as usize;
    if n == 0 || n > 600 {
        return Err(FormatError::Corrupt("loop frame count"));
    }
    let mut frames = Vec::with_capacity(n);
    for _ in 0..n {
        let f = read_image(&mut r)?;
        if f.width != k.width || f.height != k.height {
            return Err(FormatError::Corrupt(
                "loop frame size differs from its camera",
            ));
        }
        frames.push(f);
    }
    let (dw, dh) = (r.u32()?, r.u32()?);
    if dw == 0 || dh == 0 || dw > 4096 || dh > 4096 {
        return Err(FormatError::Corrupt("loop depth size"));
    }
    let raw = zstd_decode(r.bytes()?)?;
    if raw.len() != (dw * dh * 2) as usize {
        return Err(FormatError::Corrupt("loop depth decodes to the wrong size"));
    }
    let mut depth = DepthMap::new(dw, dh);
    for (i, c) in raw.as_chunks::<2>().0.iter().enumerate() {
        let mm = u16::from_le_bytes([c[0], c[1]]);
        depth.depth[i] = mm as f32 / 1000.0;
        depth.confidence[i] = if mm > 0 { 2 } else { 0 };
    }
    if !r.done() {
        return Err(FormatError::Corrupt("trailing bytes in LOOP"));
    }
    Ok(FrontLoop {
        pose,
        k,
        fps,
        frames,
        depth,
    })
}

/// Read `.3` bytes.
pub fn decode(bytes: &[u8]) -> Result<Moment, FormatError> {
    if bytes.len() < 8 || bytes[..3] != MAGIC[..3] {
        return Err(FormatError::NotAThreeFile);
    }
    if bytes[3] != MAGIC[3] {
        return Err(FormatError::UnsupportedVersion(bytes[3]));
    }
    let mut r = R::new(bytes);
    r.take(4)?;
    let count = r.u32()?;
    if count > 64 {
        return Err(FormatError::Corrupt("section count"));
    }
    let mut sections: HashMap<[u8; 4], &[u8]> = HashMap::new();
    for _ in 0..count {
        let tag: [u8; 4] = r.take(4)?.try_into().expect("4");
        let len = r.u64()?;
        let crc = r.u32()?;
        let body = r.take(usize::try_from(len).map_err(|_| FormatError::Truncated)?)?;
        if crc32(body) != crc {
            return Err(FormatError::BadChecksum(
                String::from_utf8_lossy(&tag).into_owned(),
            ));
        }
        if sections.insert(tag, body).is_some() {
            return Err(FormatError::Corrupt("a section appears twice"));
        }
    }
    if !r.done() {
        return Err(FormatError::Corrupt(
            "trailing bytes after the last section",
        ));
    }
    let sec = |t: &'static [u8; 4], name: &'static str| {
        sections
            .get(t)
            .copied()
            .ok_or(FormatError::MissingSection(name))
    };
    let (provenance, home) = parse_meta(sec(b"META", "META")?)?;
    let atlas = read_image(&mut R::new(sec(b"ATLS", "ATLS")?))?;
    let mesh = parse_mesh(sec(b"MESH", "MESH")?, atlas)?;
    mesh.validate()
        .map_err(|_| FormatError::Corrupt("the mesh is not valid"))?;
    let poster = read_image(&mut R::new(sec(b"POST", "POST")?))?;
    let front_loop = match sections.get(b"LOOP") {
        Some(b) => Some(parse_loop(b)?),
        None => None,
    };
    let surroundings = match (sections.get(b"ENVM"), sections.get(b"ENVA")) {
        (Some(m), Some(a)) => {
            let atlas = read_image(&mut R::new(a))?;
            let e = parse_mesh(m, atlas)?;
            e.validate()
                .map_err(|_| FormatError::Corrupt("the surroundings mesh is not valid"))?;
            Some(e)
        }
        (None, None) => None,
        _ => {
            return Err(FormatError::Corrupt(
                "surroundings mesh without its atlas, or the reverse",
            ))
        }
    };
    Ok(Moment {
        mesh,
        front_loop,
        provenance,
        home,
        poster,
        surroundings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_moment(with_loop: bool) -> Moment {
        // A textured tetrahedron, per-corner vertices like reconstruction makes.
        let p = [
            [0.0, 0.0, 0.0],
            [0.3, 0.0, 0.0],
            [0.0, 0.3, 0.0],
            [0.0, 0.0, 0.3],
        ];
        let tris = [[0usize, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        let mut m = TexturedMesh {
            positions: vec![],
            normals: vec![],
            uvs: vec![],
            indices: vec![],
            atlas: RgbImage::filled(64, 64, [200, 40, 40]),
        };
        for (ti, t) in tris.iter().enumerate() {
            for (k, &v) in t.iter().enumerate() {
                m.positions.push(p[v]);
                m.normals
                    .push(Vec3::from_array(p[v]).normalized().to_array());
                m.uvs
                    .push([(ti as f32 * 0.25 + k as f32 * 0.07).min(1.0), 0.5]);
                m.indices.push(m.indices.len() as u32);
            }
        }
        // Fix the zero-length normal of the origin vertex.
        for n in &mut m.normals {
            if Vec3::from_array(*n).length() < 0.5 {
                *n = [0.0, -1.0, 0.0];
            }
        }
        for x in 0..64 {
            m.atlas.set(x, 10, [255, 255, 255]);
        }
        let k = Intrinsics::from_hfov(32, 48, 0.8);
        Moment {
            mesh: m,
            front_loop: with_loop.then(|| FrontLoop {
                pose: Pose::look_at(Vec3::new(0.0, 0.1, 1.0), Vec3::ZERO, Vec3::Y),
                k,
                fps: 8.0,
                frames: (0..4)
                    .map(|i| RgbImage::filled(32, 48, [i * 50, 100, 100]))
                    .collect(),
                depth: {
                    let mut d = DepthMap::new(16, 24);
                    d.set(8, 12, 1.234, 2);
                    d
                },
            }),
            provenance: Provenance {
                mode: CaptureMode::TurnInPlace,
                depth_source: DepthSource::Synthetic,
                frames_fused: 123,
                coverage: 0.97,
                voxel_size: 0.005,
            },
            home: HomeView {
                target: Vec3::new(0.0, 0.5, 0.0),
                distance: 1.6,
                yaw: 0.0,
                pitch: -0.12,
            },
            poster: RgbImage::filled(36, 48, [20, 20, 20]),
            surroundings: None,
        }
    }

    #[test]
    fn surroundings_round_trip_and_are_optional() {
        let mut m = tiny_moment(false);
        let mut env = m.mesh.clone();
        for p in &mut env.positions {
            p[0] += 2.0;
        }
        env.atlas = RgbImage::filled(64, 64, [40, 160, 60]);
        m.surroundings = Some(env.clone());
        let back = decode(&encode(&m).unwrap()).unwrap();
        let e = back.surroundings.expect("kept");
        assert_eq!(e.positions, env.positions);
        let px = e.atlas.get(30, 30);
        assert!((px[1] as i32 - 160).abs() < 8, "{px:?}");
        // Without them, no sections are written and none come back.
        m.surroundings = None;
        let bytes = encode(&m).unwrap();
        assert!(!bytes.windows(4).any(|w| w == b"ENVM"));
        assert!(decode(&bytes).unwrap().surroundings.is_none());
    }

    #[test]
    fn a_moment_round_trips() {
        let m = tiny_moment(true);
        let bytes = encode(&m).unwrap();
        let back = decode(&bytes).unwrap();
        assert_eq!(back.mesh.positions, m.mesh.positions, "positions are exact");
        assert_eq!(back.mesh.indices.len(), m.mesh.indices.len());
        for (a, b) in back.mesh.uvs.iter().zip(&m.mesh.uvs) {
            assert!((a[0] - b[0]).abs() < 2e-5 && (a[1] - b[1]).abs() < 2e-5);
        }
        for (a, b) in back.mesh.normals.iter().zip(&m.mesh.normals) {
            assert!(Vec3::from_array(*a).dot(Vec3::from_array(*b)) > 0.9999);
        }
        assert_eq!(back.provenance, m.provenance);
        assert!((back.home.distance - 1.6).abs() < 1e-4);
        let l = back.front_loop.unwrap();
        assert_eq!(l.frames.len(), 4);
        assert!((l.depth.at(8, 12) - 1.234).abs() < 0.001);
        assert_eq!(l.pose, m.front_loop.as_ref().unwrap().pose);
        // JPEG is lossy but close.
        let px = back.mesh.atlas.get(5, 30);
        assert!(
            (px[0] as i32 - 200).abs() < 8 && (px[1] as i32 - 40).abs() < 8,
            "{px:?}"
        );
    }

    #[test]
    fn shared_vertices_are_stored_once() {
        let m = tiny_moment(false);
        let body = zstd_decode(&mesh_body(&m.mesh).unwrap()).unwrap();
        let nv = u32::from_le_bytes(body[..4].try_into().unwrap());
        // 12 corners (4 triangles), but only 4 distinct vertices.
        assert_eq!(nv, 4);
    }

    #[test]
    fn writing_is_deterministic() {
        let m = tiny_moment(true);
        assert_eq!(encode(&m).unwrap(), encode(&m).unwrap());
    }

    #[test]
    fn damage_is_detected_not_drawn() {
        let bytes = encode(&tiny_moment(true)).unwrap();
        assert_eq!(
            decode(b"PK\x03\x04hello").unwrap_err(),
            FormatError::NotAThreeFile
        );
        let mut v1 = bytes.clone();
        v1[3] = 1;
        assert_eq!(decode(&v1).unwrap_err(), FormatError::UnsupportedVersion(1));
        assert_eq!(
            decode(&bytes[..bytes.len() - 10]).unwrap_err(),
            FormatError::Truncated
        );
        // Flip one byte inside the mesh section: its checksum catches it.
        let mut flipped = bytes.clone();
        let at = bytes.windows(4).position(|w| w == b"MESH").unwrap() + 4 + 8 + 4 + 3;
        flipped[at] ^= 0x40;
        assert_eq!(
            decode(&flipped).unwrap_err(),
            FormatError::BadChecksum("MESH".into())
        );
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(matches!(
            decode(&extra).unwrap_err(),
            FormatError::Corrupt(_)
        ));
    }

    #[test]
    fn the_crc_matches_the_standard() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
}
