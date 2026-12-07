struct CameraUniform {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    light_view_proj_far: mat4x4<f32>,
    sun_dir: vec4<f32>,      // xyz = sun dir, w = time_sec
    camera_pos: vec4<f32>,   // xyz = cam pos, w = shadows_enabled (0 or 1)
    sun_color: vec4<f32>,    // rgb = sun col, w = daylight (0..1)
    fog_color: vec4<f32>,    // rgb = fog col, w = fog density
    landing_light_pos: vec4<f32>, // xyz = nose light pos, w = intensity (0..1)
    landing_light_dir: vec4<f32>, // xyz = beam dir, w = cos(half_angle)
    point_lights_pos: array<vec4<f32>, 4>, // xyz = world pos, w = radius
    point_lights_col: array<vec4<f32>, 4>, // rgb = color, w = intensity
    aircraft_shadow_info: vec4<f32>,       // xyz = aircraft pos, w = contact AO radius
    weather_fx: vec4<f32>,                 // x = precip, y = lightning, z = wiper_angle, w = aurora_intensity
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
@group(0) @binding(3)
var t_shadow_far: texture_depth_2d;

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

@vertex
fn vs_shadow_far(in: VertexInput) -> @builtin(position) vec4<f32> {
    let world_p = model_u.model * vec4<f32>(in.position, 1.0);
    return camera.light_view_proj_far * world_p;
}

fn sample_shadow_pcf(world_pos: vec3<f32>, world_n: vec3<f32>, ndotl: f32, frag_xy: vec2<f32>) -> f32 {
    if camera.camera_pos.w < 0.5 {
        return 1.0;
    }
    // World-space normal-offset bias eliminates shadow acne on thin cockpit switches & bezels
    let normal_bias = 0.008 * (1.0 - ndotl) + 0.002;
    let biased_pos = world_pos + world_n * normal_bias;
    let light_clip = camera.light_view_proj * vec4<f32>(biased_pos, 1.0);
    let ndc = light_clip.xyz / max(light_clip.w, 0.0001);
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let in_bounds = uv.x > 0.01 && uv.x < 0.99 && uv.y > 0.01 && uv.y < 0.99 && ndc.z > 0.0 && ndc.z < 1.0;
    let bias = max(0.00045 * (1.0 - ndotl), 0.00012);
    let depth = ndc.z - bias;

    // 16-tap Poisson disk with per-pixel Interleaved Gradient Noise rotation (zero grid banding!)
    var poisson = array<vec2<f32>, 16>(
        vec2<f32>(-0.94201624, -0.39906216), vec2<f32>( 0.94558609, -0.76890725),
        vec2<f32>(-0.09418410, -0.92938870), vec2<f32>( 0.34495938,  0.29387760),
        vec2<f32>(-0.91588581,  0.45771432), vec2<f32>(-0.81544232, -0.87912464),
        vec2<f32>(-0.38277543,  0.27676845), vec2<f32>( 0.97484398,  0.75648379),
        vec2<f32>( 0.44323325, -0.97511554), vec2<f32>( 0.53742981, -0.47373420),
        vec2<f32>(-0.26496911, -0.41893023), vec2<f32>( 0.79197514,  0.19090188),
        vec2<f32>(-0.24188840,  0.99706507), vec2<f32>(-0.81409955,  0.91437590),
        vec2<f32>( 0.19984126,  0.78641367), vec2<f32>( 0.14383161, -0.14100790),
    );
    let angle = fract(52.9829189 * fract(dot(frag_xy, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let ca = cos(angle);
    let sa = sin(angle);
    let radius = 2.2 / 4096.0;
    var sum = 0.0;
    for (var i: i32 = 0; i < 16; i = i + 1) {
        let p = poisson[i];
        let rot = vec2<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca) * radius;
        sum = sum + textureSampleCompare(t_shadow, s_shadow, clamp(uv + rot, vec2<f32>(0.0), vec2<f32>(1.0)), depth);
    }
    let pcf = sum / 16.0;
    let near_shadow = mix(0.30, 1.0, pcf);

    // Cascade 1 (Far 2048x2048 ±320m airport/buildings/mountains) for fragments outside Cascade 0
    let far_clip = camera.light_view_proj_far * vec4<f32>(biased_pos, 1.0);
    let far_ndc = far_clip.xyz / max(far_clip.w, 0.0001);
    let far_uv = vec2<f32>(far_ndc.x * 0.5 + 0.5, 0.5 - far_ndc.y * 0.5);
    let in_far = far_uv.x > 0.01 && far_uv.x < 0.99 && far_uv.y > 0.01 && far_uv.y < 0.99 && far_ndc.z > 0.0 && far_ndc.z < 1.0;
    let far_depth = far_ndc.z - max(0.0012 * (1.0 - ndotl), 0.0004);
    let far_texel = 1.0 / 2048.0;
    var far_sum = 0.0;
    for (var dy: i32 = -1; dy <= 1; dy = dy + 1) {
        for (var dx: i32 = -1; dx <= 1; dx = dx + 1) {
            let off = vec2<f32>(f32(dx), f32(dy)) * far_texel * 1.2;
            far_sum = far_sum + textureSampleCompare(t_shadow_far, s_shadow, clamp(far_uv + off, vec2<f32>(0.0), vec2<f32>(1.0)), far_depth);
        }
    }
    let far_shadow = select(1.0, mix(0.36, 1.0, far_sum / 9.0), in_far);
    return select(far_shadow, near_shadow, in_bounds);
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

    // 3-octave animated Pacific Ocean water wave ripples & swell on Puget Sound / coastal water
    let is_water = (in.color.b > in.color.r * 1.45) && (in.color.b > 0.30) && (abs(n.y) > 0.94);
    var wave_crest = 0.5;
    if is_water {
        let wx1 = sin(in.world_pos.x * 0.048 + time * 1.25) * cos(in.world_pos.z * 0.041 - time * 0.85) * 0.065;
        let wz1 = cos(in.world_pos.z * 0.062 + time * 1.05) * 0.065;
        let wx2 = sin(in.world_pos.x * 0.18 - time * 2.3 + in.world_pos.z * 0.13) * 0.032;
        let wz2 = cos(in.world_pos.z * 0.22 + time * 1.9 - in.world_pos.x * 0.11) * 0.032;
        let wx3 = sin(in.world_pos.x * 0.55 + in.world_pos.z * 0.48 + time * 3.4) * 0.016;
        n = normalize(vec3<f32>(n.x + wx1 + wx2 + wx3, n.y, n.z + wz1 + wz2));
        wave_crest = clamp(0.5 + (wx1 + wx2) * 5.0, 0.0, 1.0);
    }

    let ndotl = max(dot(n, l), 0.0);
    let shadow = sample_shadow_pcf(in.world_pos, n, ndotl, in.clip_position.xy);

    // Soft Ground Contact Shadow (AO) under fuselage & landing gear on runway tarmac
    let ac_delta = in.world_pos - camera.aircraft_shadow_info.xyz;
    let contact_r = max(camera.aircraft_shadow_info.w, 2.0);
    let is_ground_surface = (n.y > 0.88) && (ac_delta.y < -0.35) && (ac_delta.y > -7.5);
    let horiz_d = length(ac_delta.xz) / contact_r;
    let contact_ao = select(1.0, mix(0.56, 1.0, smoothstep(0.12, 1.05, horiz_d)), is_ground_surface);

    // Hemisphere ambient scaled by daylight level (deep realistic night darkness at 0.045) + subtle AO
    let daylight = clamp(camera.sun_color.w, 0.045, 1.0);
    let hemi = n.y * 0.5 + 0.5;
    let hemi_ao = mix(0.76, 1.0, hemi) * contact_ao;
    let ambient = mix(vec3<f32>(0.22, 0.21, 0.19), vec3<f32>(0.42, 0.52, 0.68), hemi) * daylight * hemi_ao;

    // X-Plane 11 NORMAL_METALNESS PBR (Cook-Torrance GGX specular + Metallic Fresnel F0 + Sky IBL)
    // plus Wet-Runway specular reflections when rain_intensity (camera.weather_fx.x) > 0.08
    let v = normalize(camera.camera_pos.xyz - in.world_pos);
    let h = normalize(l + v);
    let rain_wet = clamp(camera.weather_fx.x, 0.0, 1.0);
    let is_wet_ground = (n.y > 0.88) && !is_water && (rain_wet > 0.08);
    let metalness = select(clamp(nml_tex.b, 0.0, 1.0), 0.0, is_water || is_wet_ground);
    let gloss_raw = clamp(nml_tex.a, 0.15, 1.0);
    let gloss = select(
        select(gloss_raw, clamp(mix(gloss_raw, 0.88, rain_wet * 0.85), 0.15, 0.96), is_wet_ground),
        0.95,
        is_water,
    );
    let roughness = clamp(1.0 - gloss, 0.06, 0.92);
    let a2 = roughness * roughness * roughness * roughness;
    let ndoth = max(dot(n, h), 0.0);
    let ndotv = clamp(dot(n, v), 0.0, 1.0);
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    let d_ggx = a2 / max(3.14159265 * denom * denom, 0.001);
    let f0 = select(
        mix(vec3<f32>(0.04), base.rgb, metalness),
        vec3<f32>(0.06, 0.07, 0.08),
        is_water,
    );
    let fresnel_rgb = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - ndotv, 5.0);
    let spec_rgb = fresnel_rgb * clamp(d_ggx * 0.28, 0.0, 4.0) * ndotl * daylight * shadow
        * select(1.0, 1.65, is_water || is_wet_ground);
    let clearcoat = pow(ndoth, 160.0) * fresnel_rgb * (0.45 + 0.55 * gloss) * daylight * shadow;
    let env_horizon = mix(vec3<f32>(0.12, 0.20, 0.32), vec3<f32>(0.34, 0.56, 0.86), hemi);
    let ibl_str = select(
        mix(0.28, 1.05, metalness) * gloss,
        select(0.38, 0.72 * rain_wet, is_wet_ground),
        is_water || is_wet_ground,
    );
    let sky_refl = env_horizon * fresnel_rgb * ibl_str * daylight * (0.45 + 0.55 * shadow);
    let diffuse_scale = 1.0 - metalness * 0.72;

    // Night emissive *_LIT texture contribution (cabin windows, logo lights, backlit gauges)
    let night_glow = clamp(1.15 - daylight * 1.15, 0.0, 1.0);
    let emissive = lit_tex.rgb * (0.12 + night_glow * 1.45);

    // 4 Real-Time Dynamic Point Lights (Cockpit Dome/Glareshield Flood, Port Red Nav, Starboard Green Nav, Beacon/Strobe)
    var point_lit = vec3<f32>(0.0);
    for (var i: i32 = 0; i < 4; i = i + 1) {
        let lp = camera.point_lights_pos[i];
        let lc = camera.point_lights_col[i];
        if lc.w > 0.005 && lp.w > 0.1 {
            let to_l = lp.xyz - in.world_pos;
            let d_l = length(to_l);
            if d_l < lp.w {
                let atten = clamp(1.0 - d_l / lp.w, 0.0, 1.0);
                let l_dir = to_l / max(d_l, 0.001);
                let facing = select(max(dot(n, l_dir), 0.22), 0.65 + 0.35 * max(dot(n, l_dir), 0.0), i == 0);
                point_lit = point_lit + lc.rgb * (atten * atten * facing * lc.w);
            }
        }
    }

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

    // Multi-scale anti-tiling macro variation, 1:1 Puget Sound Deep Ocean Water & Lush Pacific Northwest Biomes
    let is_ground_macro = (n.y > 0.72) && !is_water;
    let is_pnw_land = !is_water && (in.color.g > in.color.r * 1.06) && (in.color.g > in.color.b * 1.06);
    let macro_v = 1.0
        + 0.10 * sin(in.world_pos.x * 0.017 + sin(in.world_pos.z * 0.013))
        + 0.08 * cos(in.world_pos.z * 0.023 - in.world_pos.x * 0.015);
    var base_rgb = select(base.rgb, base.rgb * macro_v, is_ground_macro);
    if is_water {
        // True linear-calibrated deep Pacific Northwest ocean navy-teal (renders rich navy-blue on sRGB target)
        let deep_sea = vec3<f32>(0.004, 0.026, 0.078);
        let shallow_teal = vec3<f32>(0.014, 0.072, 0.145);
        base_rgb = mix(deep_sea, shallow_teal, wave_crest * 0.60);
    } else if is_pnw_land {
        // True linear-calibrated lush Pacific Northwest evergreen conifer forests + sunlit meadows
        let f_noise = 0.5
            + 0.32 * sin(in.world_pos.x * 0.0038 + sin(in.world_pos.z * 0.0033) * 1.7)
            + 0.18 * cos(in.world_pos.z * 0.0064 - in.world_pos.x * 0.0049);
        let evergreen = vec3<f32>(0.012, 0.048, 0.014);
        let meadow = vec3<f32>(0.052, 0.108, 0.024);
        let soil_var = vec3<f32>(0.072, 0.068, 0.036);
        let biome = mix(evergreen, meadow, smoothstep(0.26, 0.76, f_noise));
        let detail = clamp(0.45 + 0.85 * tex.g, 0.42, 1.35);
        base_rgb = mix(biome, soil_var, 0.12 * (1.0 - f_noise)) * detail * macro_v;
        // Puget Sound coastal shoreline transition (damp gravel + subtle white surf foam near sea level)
        if in.world_pos.y < -124.0 && in.world_pos.y > -135.0 {
            let shore_t = smoothstep(-124.0, -131.5, in.world_pos.y);
            let foam_wave = smoothstep(0.35, 0.85, sin(in.world_pos.x * 0.14 + in.world_pos.z * 0.11 + time * 1.8));
            let beach_col = vec3<f32>(0.11, 0.10, 0.08);
            let foam_col = vec3<f32>(0.68, 0.74, 0.80);
            base_rgb = mix(base_rgb, beach_col, shore_t * 0.72);
            base_rgb = mix(base_rgb, foam_col, shore_t * foam_wave * 0.38);
        }
    }
    if !is_water && in.world_pos.y > 220.0 && n.y > 0.25 {
        let rock_blend = smoothstep(0.88, 0.56, n.y) * smoothstep(220.0, 580.0, in.world_pos.y);
        let snow_blend = smoothstep(1050.0, 1480.0, in.world_pos.y) * smoothstep(0.48, 0.78, n.y);
        base_rgb = mix(base_rgb, vec3<f32>(0.34, 0.36, 0.40) * macro_v, rock_blend * 0.78);
        base_rgb = mix(base_rgb, vec3<f32>(0.92, 0.95, 0.99), snow_blend * 0.88);
    }

    // Thunderstorm lightning flash & animated raindrop streaks on translucent cockpit glass
    let lightning = vec3<f32>(0.62, 0.76, 1.0) * camera.weather_fx.y * 0.9;
    var rain_glint = vec3<f32>(0.0);
    if base.a < 0.85 && camera.weather_fx.x > 0.12 && length(in.world_pos - camera.camera_pos.xyz) < 4.5 {
        let drop_uv = vec2<f32>(in.uv.x * 42.0, in.uv.y * 18.0 + time * 3.8);
        let drop_cell = fract(drop_uv) - vec2<f32>(0.5, 0.5);
        let drop_mask = smoothstep(0.18, 0.04, length(drop_cell * vec2<f32>(1.8, 0.75)));
        rain_glint = vec3<f32>(0.78, 0.86, 0.96) * drop_mask * camera.weather_fx.x * 0.45;
    }

    let lit = base_rgb * diffuse_scale * (ambient + lightning + point_lit + camera.sun_color.rgb * ndotl * 0.92 * shadow * contact_ao + spot)
        + camera.sun_color.rgb * (spec_rgb + clearcoat)
        + sky_refl
        + rain_glint
        + emissive;

    // Exponential atmospheric haze + low-altitude coastal/valley morning mist (mountain peaks stay crisp)
    let dist = length(in.world_pos - camera.camera_pos.xyz);
    let fog_density = max(camera.fog_color.w, 0.000025) * 0.62;
    let valley_mist = exp(-max(in.world_pos.y + 115.0, 0.0) * 0.0085) * 0.14 * (1.0 - exp(-dist * 0.00025));
    let fog = clamp((1.0 - exp(-dist * fog_density)) + valley_mist, 0.0, 0.88);
    let hdr_rgb = mix(lit, camera.fog_color.rgb, fog);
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

@fragment
fn fs_glow(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if d > 1.0 {
        discard;
    }
    let core = exp(-d * d * 18.0);
    let halo = exp(-d * d * 4.5) * 0.68;
    let col = mix(in.color.rgb, vec3<f32>(1.0, 0.99, 0.96), core * 0.78);
    let alpha = clamp((core + halo) * in.color.a, 0.0, 1.0);
    return vec4<f32>(col * (core * 1.4 + halo), alpha);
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

    // Warm Golden-Hour Mie sunset / sunrise horizon band + amber-rose crepuscular glow
    let twilight = clamp(1.0 - abs(sun_dir.y - 0.11) * 4.2, 0.0, 1.0) * (1.0 - space_blend);
    let sun_align = max(dot(ray_dir, sun_dir), 0.0);
    let horizon_band = exp(-h * 6.5);
    let golden_col = mix(vec3<f32>(0.92, 0.34, 0.12), vec3<f32>(1.0, 0.62, 0.24), pow(sun_align, 2.0));
    sky = sky + golden_col * twilight * horizon_band * (0.42 + 0.78 * pow(sun_align, 2.0));

    // Glowing Sun disc + Mie scattering halo
    if sun_dir.y > -0.08 {
        let halo = pow(sun_align, 18.0) * 0.42 + pow(sun_align, 180.0) * 0.9;
        let disc = smoothstep(0.99945, 0.99985, sun_align) * 2.4;
        sky = sky + camera.sun_color.rgb * (halo + disc) * clamp(daylight + 0.25, 0.0, 1.0);
    }

    // Procedural Full Moon disc with lunar maria + silvery-blue atmospheric night halo
    let moon_dir = normalize(vec3<f32>(-sun_dir.x * 0.65 - 0.25, max(-sun_dir.y * 0.85, 0.28), -sun_dir.z * 0.65 - 0.35));
    let moon_vis = clamp((0.48 - daylight) * 2.4, 0.0, 1.0) * (1.0 - space_blend * 0.5);
    if moon_vis > 0.01 && ray_dir.y > 0.02 {
        let moon_align = max(dot(ray_dir, moon_dir), 0.0);
        let moon_halo = pow(moon_align, 28.0) * 0.24 + pow(moon_align, 220.0) * 0.48;
        let moon_disc = smoothstep(0.9986, 0.99925, moon_align);
        let maria = 0.82 + 0.18 * sin(ray_dir.x * 165.0 + ray_dir.y * 120.0) * cos(ray_dir.z * 145.0);
        let moon_col = vec3<f32>(0.88, 0.92, 1.0);
        sky = sky + moon_col * (moon_halo + moon_disc * maria * 1.45) * moon_vis;
    }

    // Procedural pinpoint circular anti-aliased night & orbital starfield
    let star_vis = max(
        clamp((0.45 - daylight) * 2.6, 0.0, 1.0) * smoothstep(0.03, 0.22, ray_dir.y),
        space_blend * smoothstep(-0.02, 0.14, ray_dir.y),
    );
    if star_vis > 0.01 {
        let grid = ray_dir * 210.0;
        let cell = floor(grid);
        let f = fract(grid) - vec3<f32>(0.5);
        let rnd = hash31(cell);
        if rnd > 0.9925 {
            let star_d = length(f);
            let pinpoint = smoothstep(0.16, 0.02, star_d);
            let twinkle = 0.76 + 0.24 * sin(camera.sun_dir.w * 2.5 + rnd * 900.0);
            let mag = (rnd - 0.9925) / 0.0075;
            sky = sky + vec3<f32>(0.90, 0.94, 1.0) * pinpoint * (0.45 + 0.55 * mag) * twinkle * star_vis * 1.65;
        }
    }

    // Procedural Night Aurora Borealis curtains (emerald-green -> cyan -> violet ribbons)
    let aurora_str = camera.weather_fx.w * clamp((0.45 - daylight) * 2.5, 0.0, 1.0) * (1.0 - space_blend * 0.4);
    if aurora_str > 0.01 && ray_dir.y > 0.04 {
        let t_a = camera.sun_dir.w * 0.35;
        let az = atan2(ray_dir.x, -ray_dir.z);
        let wave1 = sin(az * 3.8 + t_a + sin(az * 7.5 - t_a * 0.6) * 0.7);
        let wave2 = cos(az * 5.2 - t_a * 0.8 + ray_dir.y * 4.5);
        let curtain_y = 0.22 + 0.14 * wave1 + 0.07 * wave2;
        let band = exp(-abs(ray_dir.y - curtain_y) * 9.5);
        let rays = 0.55 + 0.45 * sin(az * 28.0 + sin(az * 11.0 + t_a) * 2.0);
        let alt_fade = smoothstep(0.05, 0.22, ray_dir.y) * smoothstep(0.75, 0.28, ray_dir.y);
        let aurora_col = mix(
            vec3<f32>(0.10, 0.96, 0.52),
            vec3<f32>(0.62, 0.28, 0.98),
            smoothstep(curtain_y - 0.04, curtain_y + 0.16, ray_dir.y),
        );
        sky = sky + aurora_col * band * rays * alt_fade * aurora_str * 1.15;
    }

    // Physical 7-band Rain Rainbow arc (42° antisolar cone when raining with sun above horizon)
    let rain_bow = clamp(camera.weather_fx.x, 0.0, 1.0) * smoothstep(0.05, 0.25, daylight) * (1.0 - space_blend);
    if rain_bow > 0.05 && ray_dir.y > 0.01 {
        let anti_sun = normalize(-sun_dir);
        let cos_a = dot(ray_dir, anti_sun);
        // Primary rainbow at ~42 deg (cos = 0.743, width ~0.045)
        let bow_t = (cos_a - 0.715) / 0.055;
        if bow_t > 0.0 && bow_t < 1.0 {
            let env = sin(bow_t * 3.14159265);
            let r_c = smoothstep(0.55, 0.12, bow_t);
            let g_c = sin(bow_t * 3.14159265);
            let b_c = smoothstep(0.35, 0.92, bow_t);
            let spec = vec3<f32>(r_c, g_c * 0.92, b_c);
            sky = sky + spec * env * env * rain_bow * 0.48 * smoothstep(0.01, 0.12, ray_dir.y);
        }
    }

    return vec4<f32>(sky, 1.0);
}
