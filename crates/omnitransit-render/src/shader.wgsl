struct Frame {
    view_proj: mat4x4f,
    inv_view_proj: mat4x4f,
    light_view_proj: mat4x4f,
    sun_dir: vec4f,
    // x: shadow texel size, y: shadow samples radius (0 = one sample)
    shadow: vec4f,
};
struct Material {
    base_color: vec4f,
    // x: metallic, y: roughness
    params: vec4f,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_texture: texture_2d<f32>;
@group(1) @binding(2) var base_sampler: sampler;
@group(2) @binding(0) var shadow_map: texture_depth_2d;
@group(2) @binding(1) var shadow_sampler: sampler_comparison;

struct VertexIn {
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) m0: vec4f,
    @location(4) m1: vec4f,
    @location(5) m2: vec4f,
    @location(6) m3: vec4f,
    @location(7) n0: vec4f,
    @location(8) n1: vec4f,
    @location(9) n2: vec4f,
};
struct VertexOut {
    @builtin(position) clip: vec4f,
    // Relative to the camera.
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) glow: f32,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let model = mat4x4f(in.m0, in.m1, in.m2, in.m3);
    let world = model * vec4f(in.position, 1.0);
    var out: VertexOut;
    out.clip = frame.view_proj * world;
    out.position = world.xyz;
    out.normal = mat3x3f(in.n0.xyz, in.n1.xyz, in.n2.xyz) * in.normal;
    out.uv = in.uv;
    out.glow = in.n0.w;
    return out;
}

@vertex
fn vs_shadow(in: VertexIn) -> @builtin(position) vec4f {
    let model = mat4x4f(in.m0, in.m1, in.m2, in.m3);
    return frame.light_view_proj * model * vec4f(in.position, 1.0);
}

const HORIZON: vec3f = vec3f(0.60, 0.70, 0.82);
const SUN_COLOR: vec3f = vec3f(1.0, 0.90, 0.74);

// The sky without clouds, also used for reflections.
fn sky_color(dir: vec3f) -> vec3f {
    let up = clamp(dir.y, 0.0, 1.0);
    var color = mix(HORIZON, vec3f(0.09, 0.23, 0.58), pow(up, 0.5));
    let sun = max(dot(dir, frame.sun_dir.xyz), 0.0);
    color += SUN_COLOR * (pow(sun, 8.0) * 0.14 + pow(sun, 64.0) * 0.25);
    return color;
}

fn hash(p: vec2f) -> f32 {
    var q = fract(p * vec2f(0.1031, 0.1197));
    q += dot(q, q.yx + 33.33);
    return fract((q.x + q.y) * q.x);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2f(1.0, 0.0)), s.x),
        mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), s.x),
        s.y,
    );
}

// How much cloud there is in this direction, 0 to 1.
fn clouds(dir: vec3f) -> f32 {
    if dir.y <= 0.01 {
        return 0.0;
    }
    var p = dir.xz / (dir.y + 0.12) * 1.6;
    var sum = 0.0;
    var weight = 0.5;
    for (var i = 0; i < 5; i++) {
        sum += noise(p) * weight;
        p = p * 2.13 + vec2f(5.2, 1.3);
        weight *= 0.5;
    }
    return smoothstep(0.48, 0.78, sum) * smoothstep(0.01, 0.2, dir.y);
}

fn tonemap(c: vec3f) -> vec3f {
    return clamp((c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14), vec3f(0.0), vec3f(1.0));
}

fn sunlight(position: vec3f, normal: vec3f) -> f32 {
    // Offset along the normal to avoid self-shadowing.
    let p = frame.light_view_proj * vec4f(position + normal * 0.08, 1.0);
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) || p.z > 1.0 {
        return 1.0;
    }
    let radius = i32(frame.shadow.y);
    var lit = 0.0;
    for (var x = -radius; x <= radius; x++) {
        for (var y = -radius; y <= radius; y++) {
            let offset = vec2f(f32(x), f32(y)) * frame.shadow.x;
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + offset, p.z - 0.0005);
        }
    }
    let side = f32(2 * radius + 1);
    let edge = max(abs(p.x), abs(p.y));
    return mix(lit / (side * side), 1.0, smoothstep(0.85, 1.0, edge));
}

@fragment
fn fs_main(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    var base = textureSample(base_texture, base_sampler, in.uv) * material.base_color;
    // In a gloss-mask texture alpha marks glass instead of transparency.
    var gloss = 0.0;
    if material.params.z > 0.5 {
        gloss = clamp(1.0 - base.a / material.base_color.a, 0.0, 1.0);
        base.a = 1.0;
    }
    var n = normalize(in.normal);
    if !front {
        n = -n;
    }
    let v = normalize(-in.position);
    let l = frame.sun_dir.xyz;
    let h = normalize(v + l);
    let n_l = max(dot(n, l), 0.0);
    let n_v = max(dot(n, v), 0.001);
    let n_h = max(dot(n, h), 0.0);
    let v_h = max(dot(v, h), 0.0);

    let metallic = material.params.x;
    let roughness = mix(clamp(material.params.y, 0.08, 1.0), 0.08, gloss);
    let a2 = pow(roughness, 4.0);
    let d_base = n_h * n_h * (a2 - 1.0) + 1.0;
    let d = a2 / (3.14159 * d_base * d_base);
    let k = (roughness + 1.0) * (roughness + 1.0) / 8.0;
    let g = (n_l / (n_l * (1.0 - k) + k)) * (n_v / (n_v * (1.0 - k) + k));
    let f0 = mix(mix(vec3f(0.04), base.rgb, metallic), vec3f(0.22), gloss);
    let f = f0 + (1.0 - f0) * pow(1.0 - v_h, 5.0);
    let specular = d * g * f / max(4.0 * n_l * n_v, 0.001);
    let diffuse = (1.0 - f) * (1.0 - metallic) * base.rgb / 3.14159;

    let sun = SUN_COLOR * 3.8;
    var color = (diffuse + specular) * sun * n_l * sunlight(in.position, n);
    let ambient = mix(vec3f(0.20, 0.16, 0.12), vec3f(0.30, 0.40, 0.60), n.y * 0.5 + 0.5);
    color += base.rgb * (1.0 - metallic) * ambient;
    color += f0 * sky_color(reflect(-v, n)) * (1.0 - roughness) * 0.6;

    // The warm tint makes a lit switch stand out from a dark one.
    color += (base.rgb + vec3f(0.05, 0.025, 0.0)) * in.glow;

    let distance = length(in.position);
    let fog = 1.0 - exp(-max(distance - 40.0, 0.0) * 0.0021);
    color = mix(color, sky_color(vec3f(in.position.x, 0.0, in.position.z) / distance), fog);
    return vec4f(tonemap(color), base.a);
}

struct SkyOut {
    @builtin(position) clip: vec4f,
    @location(0) ndc: vec2f,
};

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let ndc = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    var out: SkyOut;
    // Depth 0 is the far end.
    out.clip = vec4f(ndc, 0.0, 1.0);
    out.ndc = ndc;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4f {
    let far = frame.inv_view_proj * vec4f(in.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w);
    var color = sky_color(dir);
    let cover = clouds(dir);
    color = mix(color, vec3f(0.92, 0.93, 0.96), cover * 0.85);
    let sun = max(dot(dir, frame.sun_dir.xyz), 0.0);
    color += SUN_COLOR * pow(sun, 1400.0) * 14.0 * (1.0 - cover);
    return vec4f(tonemap(color), 1.0);
}
