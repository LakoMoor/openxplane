struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,      // xyz = sun dir, w = time_sec
    camera_pos: vec4<f32>,   // xyz = cam pos, w = shadows_enabled (0 or 1)
    sun_color: vec4<f32>,    // rgb = sun col, w = daylight (0..1)
    fog_color: vec4<f32>,    // rgb = fog col, w = fog density
    landing_light_pos: vec4<f32>, // xyz = nose light pos, w = intensity (0..1)
    landing_light_dir: vec4<f32>, // xyz = beam dir, w = cos(half_angle)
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
@group(2) @binding(3)
var t_normal: texture_2d<f32>;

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
    let bias = max(0.0008 * (1.0 - ndotl), 0.00025);
    let depth = ndc.z - bias;
    let texel = 1.0 / 4096.0;
    var sum = 0.0;
    for (var dy: i32 = -1; dy <= 2; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 2; dx = dx + 1) {
            let off = vec2<f32>(f32(dx) - 0.5, f32(dy) - 0.5) * texel * 1.35;
            sum = sum + textureSampleCompare(t_shadow, s_shadow, clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
        }
    }
    let pcf = sum / 16.0;
    return select(1.0, mix(0.32, 1.0, pcf), in_bounds);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(t_diffuse, s_diffuse, in.uv);
    let lit_tex = textureSample(t_lit, s_diffuse, in.uv);
    let nml_tex = textureSample(t_normal, s_diffuse, in.uv);
    let base = tex * in.color;
    if base.a < 0.05 {
        discard;
    }

    var n = normalize(in.world_normal);
    // X-Plane 10/11 PBR Normal Map perturbation via screen-space cotangent frame
    let n_xy = nml_tex.rg * 2.0 - vec2<f32>(1.0, 1.0);
    if abs(n_xy.x) + abs(n_xy.y) > 0.025 {
        let dp1 = dpdx(in.world_pos);
        let dp2 = dpdy(in.world_pos);
        let duv1 = dpdx(in.uv);
        let duv2 = dpdy(in.uv);
        let dp2perp = cross(dp2, n);
        let dp1perp = cross(n, dp1);
        let t_raw = dp2perp * duv1.x + dp1perp * duv2.x;
        let b_raw = dp2perp * duv1.y + dp1perp * duv2.y;
        let invmax = inverseSqrt(max(dot(t_raw, t_raw), dot(b_raw, b_raw)) + 1e-6);
        let t_dir = t_raw * invmax;
        let b_dir = b_raw * invmax;
        let nz = sqrt(max(1.0 - dot(n_xy, n_xy), 0.01));
        n = normalize(t_dir * (n_xy.x * 0.85) + b_dir * (n_xy.y * 0.85) + n * nz);
    }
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

    // Hemisphere ambient scaled by daylight level (deep realistic night darkness at 0.045) + subtle AO
    let daylight = clamp(camera.sun_color.w, 0.045, 1.0);
    let hemi = n.y * 0.5 + 0.5;
    let hemi_ao = mix(0.76, 1.0, hemi);
    let ambient = mix(vec3<f32>(0.22, 0.21, 0.19), vec3<f32>(0.42, 0.52, 0.68), hemi) * daylight * hemi_ao;

    // Specular highlight & PBR Fresnel Schlick sky reflection modulated by X-Plane NML alpha glossiness
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);
    let gloss = clamp(nml_tex.a, 0.15, 1.0);
    let spec_pow = select(mix(16.0, 96.0, gloss), 84.0, is_water);
    let spec_str = select(mix(0.10, 0.55, gloss), 0.95, is_water);
    let spec = pow(max(dot(n, h), 0.0), spec_pow) * spec_str * daylight * shadow;
    let ndotv = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = mix(0.03, 0.32, pow(1.0 - ndotv, 4.0)) * gloss;
    let sky_refl = mix(vec3<f32>(0.30, 0.34, 0.40), vec3<f32>(0.55, 0.72, 0.95), hemi) * fresnel * daylight * (0.45 + 0.55 * shadow);

    // Night emissive *_LIT texture contribution (cabin windows, logo lights, backlit gauges)
    let night_glow = clamp(1.15 - daylight * 1.15, 0.0, 1.0);
    let emissive = lit_tex.rgb * (0.12 + night_glow * 1.45);

    // Subtle warm amber cockpit glareshield/dome floodlight near pilot camera at night
    let cam_dist = length(in.world_pos - camera.camera_pos.xyz);
    let cockpit_flood_atten = clamp(1.0 - cam_dist / 1.85, 0.0, 1.0);
    let cockpit_flood = vec3<f32>(1.0, 0.62, 0.28)
        * (cockpit_flood_atten * cockpit_flood_atten * night_glow * 0.22);

    // Real-time Aircraft Landing / Taxi Spotlight Cone on runway & terrain
    var spot = vec3<f32>(0.0);
    if camera.landing_light_pos.w > 0.05 {
        let to_frag = in.world_pos - camera.landing_light_pos.xyz;
        let d_spot = length(to_frag);
        if d_spot > 1.5 && d_spot < 280.0 {
            let dir_f = to_frag / d_spot;
            let align = dot(dir_f, normalize(camera.landing_light_dir.xyz));
            let cone = smoothstep(camera.landing_light_dir.w, camera.landing_light_dir.w + 0.08, align);
            let atten = clamp(1.0 - d_spot / 280.0, 0.0, 1.0);
            let facing = max(dot(n, -dir_f), 0.15);
            spot = vec3<f32>(1.0, 0.94, 0.80) * cone * atten * atten * facing * camera.landing_light_pos.w * 2.1;
        }
    }

    let lit = base.rgb * (ambient + cockpit_flood + camera.sun_color.rgb * ndotl * 0.92 * shadow + spot)
        + camera.sun_color.rgb * vec3<f32>(spec)
        + sky_refl
        + emissive;

    // Exponential atmospheric haze toward horizon sky color (w = dynamic fog density from visibility_m)
    let dist = length(in.world_pos - camera.camera_pos.xyz);
    let fog_density = max(camera.fog_color.w, 0.00003);
    let fog = 1.0 - exp(-dist * fog_density);
    let hdr_rgb = mix(lit, camera.fog_color.rgb, clamp(fog, 0.0, 0.92));
    // Soft ACES Filmic tone mapping for rich X-Plane 10/11 cockpit & exterior dynamic range
    let x = hdr_rgb * 0.95;
    let mapped = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    let final_rgb = mix(hdr_rgb, mapped, 0.45);

    return vec4<f32>(final_rgb, base.a);
}

@fragment
fn fs_unlit(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color;
}

struct SkyOutput {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> SkyOutput {
    var pts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: SkyOutput;
    let p = pts[vid];
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
}

fn hash31(p: vec3<f32>) -> f32 {
    let q = fract(p * 0.1031);
    let d = dot(q, q.yzx + vec3<f32>(33.33));
    return fract((q.x + q.y) * d);
}

@fragment
fn fs_sky(in: SkyOutput) -> @location(0) vec4<f32> {
    let world_mid = camera.inv_view_proj * vec4<f32>(in.ndc, 0.5, 1.0);
    let ray_dir = normalize(world_mid.xyz / world_mid.w - camera.camera_pos.xyz);
    let sun_dir = normalize(camera.sun_dir.xyz);
    let daylight = clamp(camera.sun_color.w, 0.0, 1.0);

    let h = clamp(ray_dir.y, 0.0, 1.0);
    // High-altitude orbital space transition (12 km -> 52 km Karman limb)
    let space_blend = smoothstep(12000.0, 50000.0, camera.camera_pos.y);

    // Rayleigh zenith-to-horizon gradient
    let day_zenith = vec3<f32>(0.14, 0.39, 0.80);
    let night_zenith = vec3<f32>(0.015, 0.025, 0.065);
    let space_black = vec3<f32>(0.003, 0.005, 0.014);
    let zenith = mix(mix(night_zenith, day_zenith, daylight), space_black, space_blend);
    let horizon = mix(camera.fog_color.rgb, vec3<f32>(0.06, 0.28, 0.72), space_blend * 0.85);
    var sky = mix(horizon, zenith, pow(h, mix(0.55, 0.24, space_blend)));

    // Glowing electric-blue Earth atmospheric limb when in near-orbit
    if space_blend > 0.05 {
        let limb_band = exp(-abs(ray_dir.y + 0.02) * 18.0);
        sky = sky + vec3<f32>(0.18, 0.56, 1.0) * limb_band * space_blend * 1.15;
    }

    // Warm sunset / sunrise horizon band
    let twilight = clamp(1.0 - abs(sun_dir.y - 0.08) * 5.0, 0.0, 1.0) * (1.0 - space_blend);
    let sun_align = max(dot(ray_dir, sun_dir), 0.0);
    let horizon_band = exp(-h * 7.5);
    sky = sky + vec3<f32>(0.85, 0.38, 0.12) * twilight * horizon_band * (0.35 + 0.65 * pow(sun_align, 2.0));

    // Glowing Sun disc + Mie scattering halo
    if sun_dir.y > -0.08 {
        let halo = pow(sun_align, 18.0) * 0.42 + pow(sun_align, 180.0) * 0.9;
        let disc = smoothstep(0.99945, 0.99985, sun_align) * 2.4;
        sky = sky + camera.sun_color.rgb * (halo + disc) * clamp(daylight + 0.25, 0.0, 1.0);
    }

    // Procedural twinkling night & orbital starfield
    let star_vis = max(
        clamp((0.45 - daylight) * 2.6, 0.0, 1.0) * smoothstep(0.03, 0.22, ray_dir.y),
        space_blend * smoothstep(-0.02, 0.14, ray_dir.y),
    );
    if star_vis > 0.01 {
        let cell = floor(ray_dir * 240.0);
        let rnd = hash31(cell);
        if rnd > 0.9945 {
            let twinkle = 0.72 + 0.28 * sin(camera.sun_dir.w * 2.5 + rnd * 900.0);
            let mag = (rnd - 0.9945) / 0.0055;
            sky = sky + vec3<f32>(0.88, 0.92, 1.0) * mag * twinkle * star_vis * 1.45;
        }
    }

    return vec4<f32>(sky, 1.0);
}
