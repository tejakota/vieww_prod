// The opaque interiors of a frame: a flat colour, nothing fetched, nothing
// blended.
//
// `scene.wgsl` can draw these too, and draws the same pixels: its SOLID
// branch, at full alpha, over anything. But it is one program for six
// materials, so a pixel of plain card costs thirty-two interpolated values,
// the branches and a read of what it is about to replace. Most of a screen is
// plain card. On a Redmi Note 7 (Adreno 512, 2026-12-29) a full-screen redraw
// of a list took 21 ms through it, and Flutter kept 60 frames a second with the
// same picture.
//
// The bindings are `scene.wgsl`'s, so the two share a pipeline layout and a
// descriptor set, and only the pipeline changes between them.

struct Uniforms {
    viewport: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;

struct DrawConstants {
    color: vec4<f32>,
    uv_kind: vec4<f32>,
    params: vec4<f32>,
    extra: vec4<f32>,
    shape: vec4<f32>,
    mask: vec4<f32>,
};

@group(0) @binding(5) var<storage, read> constants: array<DrawConstants>;

@group(0) @binding(1) var t_glyph: texture_2d<f32>;
@group(0) @binding(2) var t_image: texture_2d<f32>;
@group(0) @binding(3) var t_mask: texture_2d<f32>;
@group(0) @binding(4) var t_ramp: texture_2d<f32>;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec3<f32>,
};

@vertex
fn vs_main(
    @location(0) position: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) draw: u32,
) -> VertexOutput {
    var out: VertexOutput;
    let normalized = position / u.viewport.xy;
    out.clip_position = vec4<f32>(normalized.x * 2.0 - 1.0, 1.0 - normalized.y * 2.0, 0.0, 1.0);
    out.color = constants[draw].color.rgb;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (in.color.r < -1.0) {
        let p = vec2<i32>(in.clip_position.xy);
        return textureLoad(t_glyph, p, 0) + textureLoad(t_image, p, 0) + textureLoad(t_mask, p, 0) + textureLoad(t_ramp, p, 0);
    }
    return vec4<f32>(in.color, 1.0);
}
