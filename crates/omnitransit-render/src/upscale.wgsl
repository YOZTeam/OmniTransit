// Stretches the picture drawn at a lower resolution over the window.

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_sampler: sampler;

struct Out {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> Out {
    let corner = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Out;
    out.clip = vec4f(corner * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2f(corner.x, 1.0 - corner.y);
    return out;
}

@fragment
fn fs_main(in: Out) -> @location(0) vec4f {
    return textureSample(picture, picture_sampler, in.uv);
}
