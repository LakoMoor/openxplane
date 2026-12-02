struct CameraUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,      // xyz = sun dir, w = time_sec
    camera_pos: vec4<f32>,   // xyz = cam pos, w = shadows_enabled (0 or 1)
    sun_color: vec4<f32>,    // rgb = sun col, w = daylight (0..1)
    fog_color: vec4<f32>,
};

struct ModelUniform {
    model: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;
@group(0) @binding(1)
var t_shadow: texture_depth_2d;
@group(0) @binding(2)
var s_shadow: sampler_comparison;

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

@vertex
fn vs_shadow(in: VertexInput) -> @builtin(position) vec4<f32> {
    let world_p = model_u.model * vec4<f32>(in.position, 1.0);
    return camera.light_view_proj * world_p;
}

fn sample_shadow_pcf(world_pos: vec3<f32>, ndotl: f32) -> f32 {
    if camera.camera_pos.w < 0.5 {
        return 1.0;
    }
    let light_clip = camera.light_view_proj * vec4<f32>(world_pos, 1.0);
    let ndc = light_clip.xyz / max(light_clip.w, 0.0001);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let in_bounds = uv.x > 0.01 && uv.x < 0.99 && uv.y > 0.01 && uv.y < 0.99 && ndc.z > 0.0 && ndc.z < 1.0;
    let bias = max(0.0012 * (1.0 - ndotl), 0.0004);
    let depth = ndc.z - bias;
    let texel = 1.0 / 2048.0;
    var sum = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let off = vec2<f32>(f32(dx), f32(dy)) * texel;
            sum = sum + textureSampleCompare(t_shadow, s_shadow, clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        }
    }
    let pcf = sum / 9.0;
    return select(1.0, mix(0.42, 1.0, pcf), in_bounds);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(t_diffuse, s_diffuse, in.uv);
    let lit_tex = textureSample(t_lit, s_diffuse, in.uv);
    let base = tex * in.color;
    if base.a < 0.05 {
        discard;
    }

    var n = normalize(in.world_normal);
    let l = normalize(camera.sun_dir.xyz);
    let time = camera.sun_dir.w;

    // Animated water wave ripples on Puget Sound / coastal water
    let is_water = (in.color.b > in.color.r * 2.0) && (in.color.b > 0.35) && (abs(n.y) > 0.94);
    if is_water {
        let wx = sin(in.world_pos.x * 0.06 + time * 1.3) * cos(in.world_pos.z * 0.05 - time * 0.9) * 0.045;
        let wz = cos(in.world_pos.z * 0.07 + time * 1.1) * 0.045;
        n = normalize(vec3<f32>(n.x + wx, n.y, n.z + wz));
    }

    let ndotl = max(dot(n, l), 0.0);
    let shadow = sample_shadow_pcf(in.world_pos, ndotl);

    // Hemisphere ambient scaled by daylight level (camera.sun_color.w)
    let daylight = clamp(camera.sun_color.w, 0.15, 1.0);
    let hemi = n.y * 0.5 + 0.5;
    let ambient = mix(vec3<f32>(0.22, 0.21, 0.19), vec3<f32>(0.42, 0.52, 0.68), hemi) * daylight;

    // Specular highlight (boosted on water surfaces for realistic Puget Sound shimmer)
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);
    let spec_pow = select(32.0, 84.0, is_water);
    let spec_str = select(0.22, 0.95, is_water);
    let spec = pow(max(dot(n, h), 0.0), spec_pow) * spec_str * daylight * shadow;

    // Night emissive *_LIT texture contribution (cabin windows, logo lights, backlit gauges)
    let night_glow = clamp(1.15 - daylight * 1.15, 0.0, 1.0);
    let emissive = lit_tex.rgb * (0.12 + night_glow * 1.35);

    let lit = base.rgb * (ambient + camera.sun_color.rgb * ndotl * 0.92 * shadow)
        + camera.sun_color.rgb * vec3<f32>(spec)
        + emissive;

    // Exponential atmospheric haze toward horizon sky color (w = dynamic fog density from visibility_m)
    let dist = length(in.world_pos - camera.camera_pos.xyz);
    let fog_density = max(camera.fog_color.w, 0.00003);
    let fog = 1.0 - exp(-dist * fog_density);
    let final_rgb = mix(lit, camera.fog_color.rgb, clamp(fog, 0.0, 0.92));

    return vec4<f32>(final_rgb, base.a);
}

@fragment
fn fs_unlit(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}
