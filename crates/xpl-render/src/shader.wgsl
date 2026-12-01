struct CameraUniform {
    view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,
    camera_pos: vec4<f32>,
    sun_color: vec4<f32>,
    fog_color: vec4<f32>,
};

struct ModelUniform {
    model: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var<uniform> model_u: ModelUniform;

@group(2) @binding(0)
var t_diffuse: texture_2d<f32>;
@group(2) @binding(1)
var s_diffuse: sampler;
@group(2) @binding(2)
var t_lit: texture_2d<f32>;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let world_p = model_u.model * vec4<f32>(in.position, 1.0);
    out.world_pos = world_p.xyz;
    let n_mat = mat3x3<f32>(
        model_u.model[0].xyz,
        model_u.model[1].xyz,
        model_u.model[2].xyz,
    );
    out.world_normal = normalize(n_mat * in.normal);
    out.uv = in.uv;
    out.color = in.color;
    out.clip_position = camera.view_proj * world_p;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(t_diffuse, s_diffuse, in.uv);
    let lit_tex = textureSample(t_lit, s_diffuse, in.uv);
    let base = tex * in.color;
    if base.a < 0.05 {
        discard;
    }

    let n = normalize(in.world_normal);
    let l = normalize(camera.sun_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);

    // Hemisphere ambient scaled by daylight level (camera.sun_color.w)
    let daylight = clamp(camera.sun_color.w, 0.15, 1.0);
    let hemi = n.y * 0.5 + 0.5;
    let ambient = mix(vec3<f32>(0.22, 0.21, 0.19), vec3<f32>(0.42, 0.52, 0.68), hemi) * daylight;

    // Specular highlight (boosted on water surfaces for realistic Puget Sound shimmer)
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);
    let is_water = (in.color.b > in.color.r * 2.0) && (in.color.b > 0.35) && (abs(n.y) > 0.94);
    let spec_pow = select(32.0, 72.0, is_water);
    let spec_str = select(0.22, 0.85, is_water);
    let spec = pow(max(dot(n, h), 0.0), spec_pow) * spec_str * daylight;

    // Night emissive *_LIT texture contribution (cabin windows, logo lights, backlit gauges)
    let night_glow = clamp(1.15 - daylight * 1.15, 0.0, 1.0);
    let emissive = lit_tex.rgb * (0.12 + night_glow * 1.35);

    let lit = base.rgb * (ambient + camera.sun_color.rgb * ndotl * 0.92)
        + camera.sun_color.rgb * vec3<f32>(spec)
        + emissive;

    // Exponential atmospheric haze toward horizon sky color
    let dist = length(in.world_pos - camera.camera_pos.xyz);
    let fog = 1.0 - exp(-dist * 0.000065);
    let final_rgb = mix(lit, camera.fog_color.rgb, clamp(fog, 0.0, 0.88));

    return vec4<f32>(final_rgb, base.a);
}

@fragment
fn fs_unlit(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
