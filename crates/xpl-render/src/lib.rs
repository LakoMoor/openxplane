pub mod panel;
pub use panel::NdOverlay;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Quat, Vec3};
use panel::DynamicCockpitPanel;
use std::path::Path;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use xpl_dataref::DataRefStore;
use xpl_formats::{
    find_overlay_dsfs, AcfAircraft, ForestDef, Obj8Manipulator, Obj8Model, SceneryLibrary,
};
use xpl_world::RunwayScene;

const MAX_DRAWS_PER_FRAME: usize = 2048;
const MODEL_ALIGN: usize = 256;

/// World-space center of the 3D USS Nimitz Aircraft Carrier flight deck in Puget Sound (330m × 76m, 20m ASL).
pub const CARRIER_DECK_POS: Vec3 = Vec3::new(-4400.0, 20.0, 200.0);

/// World-space center of the 3D Offshore Oil Rig platform in Puget Sound.
pub const OIL_RIG_POS: Vec3 = Vec3::new(-4650.0, 26.0, -450.0);

/// World-space center of the 3D Perry-Class Frigate (FFG-7) sailing in Puget Sound.
pub const FRIGATE_POS: Vec3 = Vec3::new(-4320.0, 8.0, -950.0);

/// Returns `Some(deck_y)` when `(x, z)` lies on the 3D Perry-Class Frigate stern helideck.
pub fn frigate_deck_y_at(x: f32, z: f32) -> Option<f32> {
    let dx = (x - FRIGATE_POS.x).abs();
    let dz = (z - (FRIGATE_POS.z + 36.0)).abs();
    if dx <= 9.5 && dz <= 14.0 {
        Some(FRIGATE_POS.y + 0.6)
    } else {
        None
    }
}

/// Returns `Some(deck_y)` when `(x, z)` lies on the 3D Offshore Oil Rig helipad deck.
pub fn oil_rig_deck_y_at(x: f32, z: f32) -> Option<f32> {
    let dx = (x - (OIL_RIG_POS.x + 22.0)).abs();
    let dz = (z - OIL_RIG_POS.z).abs();
    if dx <= 11.5 && dz <= 11.5 {
        Some(OIL_RIG_POS.y + 1.2)
    } else {
        None
    }
}

/// Returns `Some(20.0)` when `(x, z)` lies on the 3D Aircraft Carrier flight deck in Puget Sound.
pub fn carrier_deck_y_at(x: f32, z: f32) -> Option<f32> {
    let dx = (x - CARRIER_DECK_POS.x).abs();
    let dz = (z - CARRIER_DECK_POS.z).abs();
    if dx <= 38.0 && dz <= 165.0 {
        Some(CARRIER_DECK_POS.y)
    } else {
        None
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl Vertex {
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 12,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 24,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    light_view_proj_far: [[f32; 4]; 4],
    sun_dir: [f32; 4],
    camera_pos: [f32; 4],
    sun_color: [f32; 4],
    fog_color: [f32; 4],
    landing_light_pos: [f32; 4],
    landing_light_dir: [f32; 4],
    point_lights_pos: [[f32; 4]; 4],
    point_lights_col: [[f32; 4]; 4],
    aircraft_shadow_info: [f32; 4],
    weather_fx: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct ModelUniform {
    model: [[f32; 4]; 4],
}

pub struct GpuMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    num_indices: u32,
    texture_bind_group: Arc<wgpu::BindGroup>,
    transparent: bool,
}

/// 1:1 X-Plane 10 OBJ8 cockpit visibility rule (`*_cockpit_INN.obj` vs `*_cockpit_OUT.obj`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Obj8Visibility {
    Always,
    InteriorOnly,
    ExteriorOnly,
}

impl Obj8Visibility {
    pub fn from_filename(fname: &str) -> Self {
        let lower = fname.to_ascii_lowercase();
        if lower.ends_with("_cockpit_inn.obj") {
            Self::InteriorOnly
        } else if lower.ends_with("_cockpit_out.obj") {
            Self::ExteriorOnly
        } else {
            Self::Always
        }
    }

    pub fn is_visible(self, is_external: bool) -> bool {
        match self {
            Self::Always => true,
            Self::InteriorOnly => !is_external,
            Self::ExteriorOnly => is_external,
        }
    }
}

pub struct Obj8RenderPart {
    pub name: String,
    pub model: Obj8Model,
    pub mesh: GpuMesh,
    pub offset_rel_cg: Vec3,
    pub visibility: Obj8Visibility,
}

pub struct AircraftRenderable {
    pub parts: Vec<Obj8RenderPart>,
    pub dynamic_panel: Option<DynamicCockpitPanel>,
}

pub struct SceneryInstance {
    pub mesh_idx: usize,
    pub transform: Mat4,
}

const MSAA_SAMPLES: u32 = 4;

pub struct SceneRenderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    msaa_view: wgpu::TextureView,
    shadow_view: wgpu::TextureView,
    shadow_far_view: wgpu::TextureView,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_far_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    opaque_pipeline: wgpu::RenderPipeline,
    alpha_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    glow_pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    shadow_camera_bg: wgpu::BindGroup,
    pub shadows_enabled: bool,
    pub visibility_m: f32,
    pub landing_light_on: bool,
    pub precipitation: f32,
    pub lightning_flash: f32,
    pub wiper_angle_rad: f32,
    /// Procedural Night Aurora Borealis curtain intensity (`0.0..1.0`, mapped to `weather_fx.w`).
    pub aurora_intensity: f32,
    airport_beacons: Vec<Vec3>,
    frame_time_sec: f32,
    model_buffer: wgpu::Buffer,
    model_bind_group: wgpu::BindGroup,
    texture_bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    black_lit_view: wgpu::TextureView,
    flat_normal_view: wgpu::TextureView,
    white_texture_bg: Arc<wgpu::BindGroup>,
    terrain_tex_bg: Arc<wgpu::BindGroup>,
    pub egui_renderer: egui_wgpu::Renderer,
    pub world_meshes: Vec<GpuMesh>,
    pub terrain_center_xz: (f32, f32),
    pub scenery_meshes: Vec<GpuMesh>,
    pub scenery_instances: Vec<SceneryInstance>,
    pub aircraft: Option<AircraftRenderable>,
    /// Glowing green 3D ATC taxi-route guidance ribbon (`Show Taxi Route`)
    pub active_taxi_route_mesh: Option<GpuMesh>,
    /// World positions of airport `apt.dat` windsocks for dynamic wind orientation
    pub windsock_positions: Vec<Vec3>,
    /// Dynamically oriented orange 3D windsock cones
    pub windsock_mesh: Option<GpuMesh>,
    /// Live 3D particle system (touchdown tire smoke, FL280 contrails, wingtip vortices)
    pub particles: ParticleSystem,
    /// Dynamic vertical camera FOV in degrees (28°..95°, synced with 3D cockpit raycasting)
    pub fov_deg: f32,
    /// Batched shaded 3D meshes for AI, VATSIM, Multiplayer & XPLM 3.0 traffic aircraft
    traffic_mesh: Option<GpuMesh>,
    ground_services_mesh: Option<GpuMesh>,
    ambient_actors_mesh: Option<GpuMesh>,
    road_segments: Vec<(Vec3, Vec3)>,
    /// HDR nav & beacon light halos for active 3D traffic aircraft
    traffic_lights: Vec<(Vec3, f32, [f32; 4])>,
}

/// Live 3D traffic aircraft pose (AI, VATSIM online pilots, Multiplayer, XPLM 3.0 instances).
#[derive(Debug, Clone, Copy)]
pub struct TrafficAircraftInstance {
    pub position: Vec3,
    pub orientation: Quat,
    pub is_heavy: bool,
    pub livery_color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub size_m: f32,
    pub growth_mps: f32,
    pub age: f32,
    pub max_age: f32,
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Default)]
pub struct ParticleSystem {
    pub items: Vec<Particle>,
}

impl ParticleSystem {
    pub const MAX_PARTICLES: usize = 256;

    pub fn spawn_touchdown_smoke(&mut self, pos: Vec3) {
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::TAU / 8.0;
            self.push(Particle {
                pos: pos + Vec3::new(a.cos() * 0.4, 0.25, a.sin() * 0.4),
                vel: Vec3::new(a.cos() * 1.4, 1.2 + (i % 3) as f32 * 0.35, a.sin() * 1.4),
                size_m: 1.1,
                growth_mps: 2.2,
                age: 0.0,
                max_age: 2.4,
                color: [0.85, 0.87, 0.90, 0.55],
            });
        }
    }

    pub fn spawn_contrail(&mut self, pos: Vec3) {
        self.push(Particle {
            pos,
            vel: Vec3::new(0.0, -0.15, 0.0),
            size_m: 1.6,
            growth_mps: 1.8,
            age: 0.0,
            max_age: 5.5,
            color: [0.92, 0.95, 1.0, 0.42],
        });
    }

    pub fn spawn_wingtip_vortex(&mut self, pos: Vec3) {
        self.push(Particle {
            pos,
            vel: Vec3::new(0.0, -0.35, 0.0),
            size_m: 0.55,
            growth_mps: 0.9,
            age: 0.0,
            max_age: 1.8,
            color: [0.90, 0.94, 0.98, 0.36],
        });
    }

    /// Spawn an expanding ring of swirling rotor-downwash dust/spray particles under a hovering helicopter or VTOL.
    pub fn spawn_rotor_downwash(&mut self, ground_center: Vec3) {
        for i in 0..10 {
            let a = (i as f32) * std::f32::consts::TAU / 10.0;
            self.push(Particle {
                pos: ground_center + Vec3::new(a.cos() * 2.2, 0.35, a.sin() * 2.2),
                vel: Vec3::new(a.cos() * 5.8, 0.65 + (i % 3) as f32 * 0.25, a.sin() * 5.8),
                size_m: 1.35,
                growth_mps: 2.6,
                age: 0.0,
                max_age: 1.6,
                color: [0.80, 0.77, 0.72, 0.44],
            });
        }
    }

    /// Spawn twin white seaplane water-spray wake plumes along both sides of the hull on water takeoff/landing.
    pub fn spawn_water_spray(&mut self, hull_pos: Vec3, fwd: Vec3, speed_mps: f32) {
        let right = Vec3::new(-fwd.z, 0.0, fwd.x).normalize_or_zero();
        let spread = (speed_mps * 0.14).clamp(1.5, 6.5);
        for side in [-1.0_f32, 1.0] {
            for k in 0..3 {
                let back = k as f32 * 1.6;
                self.push(Particle {
                    pos: hull_pos - fwd * back + right * (side * (1.8 + k as f32 * 0.4)) + Vec3::Y * 0.4,
                    vel: -fwd * (speed_mps * 0.25) + right * (side * spread) + Vec3::Y * (1.6 + k as f32 * 0.5),
                    size_m: 1.45,
                    growth_mps: 2.9,
                    age: 0.0,
                    max_age: 1.9,
                    color: [0.94, 0.97, 1.0, 0.62],
                });
            }
        }
    }

    /// Spawn glowing orange flame core + billowing dark charcoal engine-fire smoke plume.
    pub fn spawn_engine_fire_plume(&mut self, nacelle_pos: Vec3, air_vel: Vec3) {
        // Bright orange-red flame core right at the nacelle
        self.push(Particle {
            pos: nacelle_pos,
            vel: air_vel * 0.18 + Vec3::new(0.0, 0.4, 0.0),
            size_m: 1.5,
            growth_mps: 1.4,
            age: 0.0,
            max_age: 0.45,
            color: [1.0, 0.42, 0.06, 0.92],
        });
        // Billowing black/charcoal smoke puffs streaming aft
        for k in 0..3 {
            let jitter = (k as f32 - 1.0) * 0.45;
            self.push(Particle {
                pos: nacelle_pos + Vec3::new(jitter, jitter * 0.5, jitter),
                vel: air_vel * 0.12 + Vec3::new(jitter * 1.2, 1.1 + k as f32 * 0.35, 0.0),
                size_m: 1.85,
                growth_mps: 3.4,
                age: 0.0,
                max_age: 2.8,
                color: [0.14, 0.13, 0.13, 0.78],
            });
        }
    }

    /// Spawn dense white steam catapult vapor plumes billowing along the carrier deck track.
    pub fn spawn_catapult_steam(&mut self, deck_pos: Vec3) {
        for k in 0..5 {
            let off = (k as f32 - 2.0) * 1.8;
            self.push(Particle {
                pos: deck_pos + Vec3::new(off * 0.5, 0.35, off),
                vel: Vec3::new(off * 0.65, 2.2 + (k % 3) as f32 * 0.4, -2.5),
                size_m: 1.6,
                growth_mps: 3.6,
                age: 0.0,
                max_age: 2.2,
                color: [0.95, 0.97, 1.0, 0.68],
            });
        }
    }

    /// Spawn a blazing 3D hillside forest fire (orange flame tongues + towering dark smoke column).
    pub fn spawn_wildfire(&mut self, center: Vec3) {
        for k in 0..3 {
            let ox = (k as f32 - 1.0) * 7.5;
            self.push(Particle {
                pos: center + Vec3::new(ox, 1.5, (k as f32 - 1.0) * 4.5),
                vel: Vec3::new(0.8, 4.5 + k as f32 * 0.9, 0.5),
                size_m: 4.2,
                growth_mps: 2.2,
                age: 0.0,
                max_age: 0.9,
                color: [1.0, 0.38, 0.05, 0.92],
            });
            self.push(Particle {
                pos: center + Vec3::new(ox * 0.8, 5.5, (k as f32 - 1.0) * 3.5),
                vel: Vec3::new(1.8, 8.5 + k as f32 * 1.4, 1.2),
                size_m: 6.5,
                growth_mps: 5.5,
                age: 0.0,
                max_age: 3.8,
                color: [0.18, 0.17, 0.17, 0.72],
            });
        }
    }

    /// Spawn a cascading 3D water-bomber fire-retardant drop curtain (CL-415).
    pub fn spawn_water_bomb_drop(&mut self, pos: Vec3, vel: Vec3) {
        for k in 0..6 {
            let off = (k as f32 - 2.5) * 1.1;
            self.push(Particle {
                pos: pos + Vec3::new(off, -1.2, off * 0.5),
                vel: vel * 0.45 + Vec3::new(off * 1.2, -9.5 - (k % 3) as f32 * 1.5, 0.0),
                size_m: 2.4,
                growth_mps: 4.2,
                age: 0.0,
                max_age: 2.2,
                color: [0.92, 0.97, 1.0, 0.78],
            });
        }
    }

    /// Spawn glowing orange-magenta hypersonic re-entry plasma shock sheath around Space Shuttle.
    pub fn spawn_reentry_plasma(&mut self, nose_pos: Vec3, fwd: Vec3) {
        let right = Vec3::new(-fwd.z, 0.0, fwd.x).normalize_or_zero();
        for k in 0..5 {
            let side = (k as f32 - 2.0) * 2.2;
            let col = if k % 2 == 0 {
                [1.0, 0.46, 0.12, 0.88] // incandescent orange shock plasma
            } else {
                [0.98, 0.24, 0.68, 0.76] // ionized nitrogen magenta glow
            };
            self.push(Particle {
                pos: nose_pos + right * side - fwd * (side.abs() * 0.8),
                vel: -fwd * 42.0 + right * (side * 2.2) + Vec3::Y * 3.5,
                size_m: 3.4,
                growth_mps: 5.5,
                age: 0.0,
                max_age: 0.85,
                color: col,
            });
        }
    }

    /// Spawn classic dark turbojet exhaust smoke trail (e.g. 8-engine B-52G NASA climb).
    pub fn spawn_jet_exhaust_smoke(&mut self, nozzle_pos: Vec3, fwd: Vec3) {
        self.push(Particle {
            pos: nozzle_pos,
            vel: -fwd * 18.0 + Vec3::Y * 0.8,
            size_m: 1.5,
            growth_mps: 3.2,
            age: 0.0,
            max_age: 2.2,
            color: [0.16, 0.16, 0.18, 0.62],
        });
    }

    /// Spawn vectored-nozzle VTOL exhaust & deck-wash mist beneath Harrier during vertical landing.
    pub fn spawn_vtol_hover_plume(&mut self, nozzle_pos: Vec3, down_dir: Vec3) {
        for k in 0..4 {
            let ang = k as f32 * std::f32::consts::FRAC_PI_2;
            let rad_dir = Vec3::new(ang.cos(), 0.0, ang.sin());
            self.push(Particle {
                pos: nozzle_pos + down_dir * 1.4,
                vel: down_dir * 16.0 + rad_dir * 9.5,
                size_m: 1.3,
                growth_mps: 4.5,
                age: 0.0,
                max_age: 0.9,
                color: [0.85, 0.88, 0.92, 0.58],
            });
        }
    }

    /// Spawn glowing JATO / RATO rocket booster flame + dense white rocket exhaust smoke.
    pub fn spawn_jato_rocket_smoke(&mut self, nozzle_pos: Vec3, fwd: Vec3) {
        self.push(Particle {
            pos: nozzle_pos,
            vel: -fwd * 32.0,
            size_m: 1.6,
            growth_mps: 2.5,
            age: 0.0,
            max_age: 0.35,
            color: [1.0, 0.72, 0.22, 0.95],
        });
        self.push(Particle {
            pos: nozzle_pos - fwd * 2.2,
            vel: -fwd * 18.0 + Vec3::Y * 1.4,
            size_m: 2.4,
            growth_mps: 5.8,
            age: 0.0,
            max_age: 2.4,
            color: [0.96, 0.97, 0.99, 0.76],
        });
    }

    /// Spawn incandescent XLR99 rocket exhaust Mach shock diamonds (North American X-15).
    pub fn spawn_rocket_mach_diamonds(&mut self, nozzle_pos: Vec3, fwd: Vec3) {
        for k in 0..6 {
            let d = (k as f32 + 0.5) * 2.4;
            let col = if k % 2 == 0 {
                [1.0, 0.96, 0.84, 0.95] // incandescent shock diamond core
            } else {
                [1.0, 0.52, 0.16, 0.82] // amber-orange rocket plume
            };
            self.push(Particle {
                pos: nozzle_pos - fwd * d,
                vel: -fwd * 55.0,
                size_m: (1.5 - k as f32 * 0.16).max(0.55),
                growth_mps: 0.6,
                age: 0.0,
                max_age: 0.25,
                color: col,
            });
        }
    }

    fn push(&mut self, p: Particle) {
        if self.items.len() >= Self::MAX_PARTICLES {
            self.items.remove(0);
        }
        self.items.push(p);
    }

    pub fn step(&mut self, dt: f32) {
        for p in &mut self.items {
            p.age += dt;
            p.pos += p.vel * dt;
            p.size_m += p.growth_mps * dt;
        }
        self.items.retain(|p| p.age < p.max_age);
    }
}

impl SceneRenderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        config: wgpu::SurfaceConfiguration,
    ) -> Self {
        Self::new_with_format(device, queue, config.format, config.width, config.height, Some(config))
    }

    pub fn new_headless(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
    ) -> Self {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        Self::new_with_format(device, queue, format, width, height, Some(config))
    }

    fn new_with_format(
        device: wgpu::Device,
        queue: wgpu::Queue,
        _format: wgpu::TextureFormat,
        _width: u32,
        _height: u32,
        config_opt: Option<wgpu::SurfaceConfiguration>,
    ) -> Self {
        let config = config_opt.unwrap();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("openxplane_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("camera_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Depth,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Depth,
                    },
                    count: None,
                },
            ],
        });

        let model_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<ModelUniform>() as u64,
                    ),
                },
                count: None,
            }],
        });

        let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("texture_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            multisampled: false,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        },
                        count: None,
                    },
                ],
            });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("main_pipeline_layout"),
            bind_group_layouts: &[&camera_bgl, &model_bgl, &texture_bind_group_layout],
            push_constant_ranges: &[],
        });

        let opaque_pipeline = create_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            config.format,
            false,
        );
        let alpha_pipeline = create_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            config.format,
            true,
        );
        let line_pipeline = create_line_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            config.format,
        );
        let glow_pipeline = create_glow_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            config.format,
        );

        let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_map_4096"),
            size: wgpu::Extent3d {
                width: 4096,
                height: 4096,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_far_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shadow_map_far_2048"),
            size: wgpu::Extent3d {
                width: 2048,
                height: 2048,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let shadow_far_view = shadow_far_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow_cmp_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });

        let shadow_camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shadow_camera_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let shadow_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow_pipeline_layout"),
            bind_group_layouts: &[&shadow_camera_bgl, &model_bgl],
            push_constant_ranges: &[],
        });
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_pipeline"),
            layout: Some(&shadow_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow",
                buffers: &[Vertex::layout()],
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let shadow_far_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow_far_pipeline"),
            layout: Some(&shadow_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_shadow_far",
                buffers: &[Vertex::layout()],
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 2.0,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let sky_pl_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky_pipeline_layout"),
            bind_group_layouts: &[&camera_bgl],
            push_constant_ranges: &[],
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky_pipeline"),
            layout: Some(&sky_pl_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_sky",
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_sky",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: MSAA_SAMPLES,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        });

        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera_uniform"),
            contents: bytemuck::bytes_of(&CameraUniform {
                view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                inv_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                light_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                light_view_proj_far: Mat4::IDENTITY.to_cols_array_2d(),
                sun_dir: [0.45, 0.78, 0.42, 0.0],
                camera_pos: [0.0, 2.0, 10.0, 1.0],
                sun_color: [0.98, 0.95, 0.88, 1.0],
                fog_color: [0.62, 0.77, 0.92, 0.000065],
                landing_light_pos: [0.0, 0.0, 0.0, 0.0],
                landing_light_dir: [0.0, -0.2, -1.0, 0.92],
                point_lights_pos: [[0.0; 4]; 4],
                point_lights_col: [[0.0; 4]; 4],
                aircraft_shadow_info: [0.0, 0.0, 0.0, 6.0],
                weather_fx: [0.0; 4],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let shadow_camera_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shadow_camera_bg"),
            layout: &shadow_camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("camera_bg"),
            layout: &camera_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadow_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&shadow_far_view),
                },
            ],
        });

        let model_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("model_dynamic_uniform"),
            size: (MAX_DRAWS_PER_FRAME * MODEL_ALIGN) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let model_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("model_bg"),
            layout: &model_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &model_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<ModelUniform>() as u64),
                }),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let black_lit_view = create_rgba_texture_view(
            &device,
            &queue,
            1,
            1,
            &[0, 0, 0, 255],
            "black_lit_1x1",
        );
        let flat_normal_view = create_linear_rgba_texture_view(
            &device,
            &queue,
            1,
            1,
            &[128, 128, 0, 110],
            "flat_normal_1x1",
        );

        let white_texture_bg = Arc::new(create_rgba_texture_bg(
            &device,
            &queue,
            &texture_bind_group_layout,
            &sampler,
            &black_lit_view,
            &flat_normal_view,
            1,
            1,
            &[255, 255, 255, 255],
            "white_1x1",
        ));

        let depth_view = create_depth_view(&device, config.width.max(1), config.height.max(1));
        let msaa_view = create_msaa_view(&device, config.width.max(1), config.height.max(1), config.format);
        let egui_fmt = non_srgb_ui_format(config.format);
        let egui_renderer = egui_wgpu::Renderer::new(&device, egui_fmt, None, 1, false);

        Self {
            device,
            queue,
            config,
            depth_view,
            msaa_view,
            shadow_view,
            shadow_far_view,
            shadow_pipeline,
            shadow_far_pipeline,
            sky_pipeline,
            opaque_pipeline,
            alpha_pipeline,
            line_pipeline,
            glow_pipeline,
            camera_buffer,
            camera_bind_group,
            shadow_camera_bg,
            shadows_enabled: true,
            visibility_m: 20_000.0,
            landing_light_on: true,
            precipitation: 0.0,
            lightning_flash: 0.0,
            wiper_angle_rad: 0.0,
            aurora_intensity: 0.0,
            airport_beacons: Vec::new(),
            frame_time_sec: 0.0,
            model_buffer,
            model_bind_group,
            texture_bind_group_layout,
            sampler,
            black_lit_view,
            flat_normal_view,
            terrain_tex_bg: white_texture_bg.clone(),
            white_texture_bg,
            egui_renderer,
            world_meshes: Vec::new(),
            terrain_center_xz: (0.0, 0.0),
            scenery_meshes: Vec::new(),
            scenery_instances: Vec::new(),
            aircraft: None,
            active_taxi_route_mesh: None,
            windsock_positions: Vec::new(),
            windsock_mesh: None,
            particles: ParticleSystem::default(),
            fov_deg: 58.0,
            traffic_mesh: None,
            ground_services_mesh: None,
            ambient_actors_mesh: None,
            road_segments: Vec::new(),
            traffic_lights: Vec::new(),
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.depth_view = create_depth_view(&self.device, width, height);
        self.msaa_view = create_msaa_view(&self.device, width, height, self.config.format);
    }

    pub fn load_runway_scene(&mut self, scene: &RunwayScene) {
        self.load_runway_scene_internal(scene, None);
    }

    pub fn load_runway_scene_textured(&mut self, scene: &RunwayScene, xplane_dir: &Path) {
        self.load_runway_scene_internal(scene, Some(xplane_dir));
    }

    fn load_runway_scene_internal(&mut self, scene: &RunwayScene, xplane_dir: Option<&Path>) {
        self.world_meshes.clear();
        self.terrain_center_xz = (0.0, 0.0);

        // Load real X-Plane 10 Pacific Northwest conifer forest terrain texture (fallback -> Mixed -> apt_tmp_wet)
        let terrain_bg = xplane_dir
            .and_then(|xp| {
                let candidates = [
                    xp.join("Resources/bitmaps/terrain/forest/Conifer0_000.dds"),
                    xp.join("Resources/bitmaps/terrain/forest/Mixed0_000.dds"),
                    xp.join("Resources/default scenery/1000 world terrain/textures10/apt/apt_tmp_wet.dds"),
                ];
                let p = candidates.into_iter().find(|c| c.is_file())?;
                load_image_texture_bg(
                    &self.device,
                    &self.queue,
                    &self.texture_bind_group_layout,
                    &self.sampler,
                    &self.black_lit_view,
                    &self.flat_normal_view,
                    &p,
                    None,
                    None,
                )
                .map(Arc::new)
            })
            .unwrap_or_else(|| self.white_texture_bg.clone());
        self.terrain_tex_bg = terrain_bg.clone();

        let runway_bg = xplane_dir
            .and_then(|xp| {
                let p = xp.join("Resources/bitmaps/runways/asphalt/rway_pave.dds");
                load_image_texture_bg(
                    &self.device,
                    &self.queue,
                    &self.texture_bind_group_layout,
                    &self.sampler,
                    &self.black_lit_view,
                    &self.flat_normal_view,
                    &p,
                    None,
                    None,
                )
                .map(Arc::new)
            })
            .unwrap_or_else(|| self.white_texture_bg.clone());

        let textured_terrain = !Arc::ptr_eq(&terrain_bg, &self.white_texture_bg);
        let textured_runway = !Arc::ptr_eq(&runway_bg, &self.white_texture_bg);

        // 1. Real DSF 3D terrain mesh (textured with apt_tmp_wet.dds)
        let (g_verts, g_idxs) = if scene.has_any_dsf() {
            build_dsf_terrain_mesh(scene, 0.0, 0.0, 14_000.0, 140, textured_terrain)
        } else {
            build_ground_mesh(14_000.0, 400.0)
        };
        self.world_meshes
            .push(self.upload_mesh(&g_verts, &g_idxs, terrain_bg, false));

        // 2. Taxiway polygons (apt.dat 110 records)
        let mut tw_verts = Vec::new();
        let mut tw_idxs = Vec::new();
        for (tw_idx, tw) in scene.taxiways.iter().enumerate() {
            append_taxiway_polygon(
                &mut tw_verts,
                &mut tw_idxs,
                &tw.points,
                tw.surface_code,
                0.004 + (tw_idx % 12) as f32 * 0.001,
            );
        }
        if !tw_verts.is_empty() {
            self.world_meshes.push(self.upload_mesh(
                &tw_verts,
                &tw_idxs,
                runway_bg.clone(),
                false,
            ));
        }

        // 3. Textured Runways from apt.dat (asphalt surface + crisp white markings)
        let mut rwy_surf_verts = Vec::new();
        let mut rwy_surf_idxs = Vec::new();
        let mut rwy_mark_verts = Vec::new();
        let mut rwy_mark_idxs = Vec::new();
        for rwy in &scene.runways {
            append_runway_geometry(
                &mut rwy_surf_verts,
                &mut rwy_surf_idxs,
                &mut rwy_mark_verts,
                &mut rwy_mark_idxs,
                rwy.end1,
                rwy.end2,
                rwy.width_m,
                textured_runway,
            );
            append_runway_designator_glyphs(
                &mut rwy_mark_verts,
                &mut rwy_mark_idxs,
                rwy.end1,
                rwy.end2,
                rwy.width_m,
                &rwy.end1_name,
                &rwy.end2_name,
            );
        }
        if !rwy_surf_verts.is_empty() {
            self.world_meshes
                .push(self.upload_mesh(&rwy_surf_verts, &rwy_surf_idxs, runway_bg, false));
        }
        if !rwy_mark_verts.is_empty() {
            // 3b. Painted apt.dat v1000 Yellow Taxiway Centerlines (120 records), 3D Windsocks (19),
            // 3D Rotating Airport Beacons (18), and 3D Illuminated Taxiway Signs (20)!
            let yellow = [0.95, 0.78, 0.14, 1.0];
            let white_line = [0.92, 0.92, 0.90, 1.0];
            for pl in &scene.painted_lines {
                let col = if pl.line_type >= 20 && pl.line_type <= 29 {
                    white_line
                } else {
                    yellow
                };
                let half_w = if pl.line_type == 3 || pl.line_type == 4 { 0.24 } else { 0.14 };
                for seg in pl.points.windows(2) {
                    let a = seg[0] + Vec3::Y * 0.035;
                    let b = seg[1] + Vec3::Y * 0.035;
                    let d = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
                    let len = d.length();
                    if !(0.2..=500.0).contains(&len) {
                        continue;
                    }
                    let right = Vec3::new(-d.z / len, 0.0, d.x / len) * half_w;
                    push_quad(
                        &mut rwy_mark_verts,
                        &mut rwy_mark_idxs,
                        a - right,
                        a + right,
                        b + right,
                        b - right,
                        col,
                    );
                }
            }
            // 3D Windsocks (static white mast here; dynamic wind-oriented orange cones updated via `update_windsocks`)
            self.windsock_positions.clear();
            for ws in &scene.windsocks {
                let p = Vec3::new(ws.position.x, scene.sample_ground_y_local(ws.position.x, ws.position.z), ws.position.z);
                self.windsock_positions.push(p);
                let pole_ring = [
                    p + Vec3::new(-0.08, 0.0, -0.08),
                    p + Vec3::new(0.08, 0.0, -0.08),
                    p + Vec3::new(0.08, 0.0, 0.08),
                    p + Vec3::new(-0.08, 0.0, 0.08),
                ];
                let start_v = rwy_mark_verts.len();
                append_extruded_facade(&mut rwy_mark_verts, &mut rwy_mark_idxs, &pole_ring, 4.8, 0);
                for v in &mut rwy_mark_verts[start_v..] {
                    v.color = [0.85, 0.86, 0.88, 1.0];
                }
            }
            // 3D Taxiway Signs (yellow/black airport guidance signs along taxiways)
            for sign in scene.taxi_signs.iter().take(120) {
                let p = Vec3::new(sign.position.x, scene.sample_ground_y_local(sign.position.x, sign.position.z), sign.position.z);
                let hdg = sign.heading_rad;
                let right = Vec3::new(hdg.cos(), 0.0, hdg.sin());
                let fwd = Vec3::new(hdg.sin(), 0.0, -hdg.cos());
                let hw = (0.65 + (sign.text.len().min(12) as f32) * 0.12).min(2.2);
                let ring = [
                    p - right * hw - fwd * 0.14,
                    p + right * hw - fwd * 0.14,
                    p + right * hw + fwd * 0.14,
                    p - right * hw + fwd * 0.14,
                ];
                let sv = rwy_mark_verts.len();
                append_extruded_facade(&mut rwy_mark_verts, &mut rwy_mark_idxs, &ring, 0.95, 0);
                for v in &mut rwy_mark_verts[sv..] {
                    v.color = if sign.text.contains("{@R}") {
                        [0.85, 0.14, 0.12, 1.0]
                    } else {
                        [0.95, 0.78, 0.12, 1.0]
                    };
                }
            }
            // 3D Airport Rotating Beacon Towers
            self.airport_beacons.clear();
            for bcn in &scene.beacons {
                let p = Vec3::new(bcn.position.x, scene.sample_ground_y_local(bcn.position.x, bcn.position.z), bcn.position.z);
                self.airport_beacons.push(p + Vec3::Y * 14.8);
                let ring = [
                    p + Vec3::new(-0.45, 0.0, -0.45),
                    p + Vec3::new(0.45, 0.0, -0.45),
                    p + Vec3::new(0.45, 0.0, 0.45),
                    p + Vec3::new(-0.45, 0.0, 0.45),
                ];
                let bv = rwy_mark_verts.len();
                append_extruded_facade(&mut rwy_mark_verts, &mut rwy_mark_idxs, &ring, 14.0, 0);
                for v in &mut rwy_mark_verts[bv..] {
                    v.color = [0.68, 0.72, 0.76, 1.0];
                }
            }
            self.world_meshes.push(self.upload_mesh(
                &rwy_mark_verts,
                &rwy_mark_idxs,
                self.white_texture_bg.clone(),
                false,
            ));
        }

        // 4. 3D Terminal Jetways from apt.dat 1300 / 15 gate positions
        if !scene.gates.is_empty() {
            let mut gate_verts = Vec::new();
            let mut gate_idxs = Vec::new();
            for (g_idx, gate) in scene.gates.iter().take(48).enumerate() {
                let hdg = gate.heading_rad;
                let fwd = Vec3::new(hdg.sin(), 0.0, -hdg.cos());
                let right = Vec3::new(hdg.cos(), 0.0, hdg.sin());
                // Jetway boarding bridge angled to the left-front of the parked aircraft
                let base = Vec3::new(gate.position.x, gate.position.y, gate.position.z)
                    + fwd * 14.0
                    - right * 7.5;
                let bridge_len = 16.0;
                let half_w = 1.6;
                let ring = [
                    base - right * half_w,
                    base + right * half_w,
                    base + fwd * bridge_len + right * half_w,
                    base + fwd * bridge_len - right * half_w,
                ];
                append_extruded_facade(&mut gate_verts, &mut gate_idxs, &ring, 6.2, g_idx);
            }
            if !gate_verts.is_empty() {
                for v in &mut gate_verts {
                    v.color = [0.56, 0.60, 0.65, 1.0];
                }
                self.world_meshes.push(self.upload_mesh(
                    &gate_verts,
                    &gate_idxs,
                    self.white_texture_bg.clone(),
                    false,
                ));
            }
        }

        // 5. 3D USS Nimitz Aircraft Carrier floating in Puget Sound (330m × 76m deck at y=20m)
        let mut carrier_verts = Vec::new();
        let mut carrier_idxs = Vec::new();
        append_aircraft_carrier_mesh(&mut carrier_verts, &mut carrier_idxs, CARRIER_DECK_POS);
        append_oil_rig_mesh(&mut carrier_verts, &mut carrier_idxs, OIL_RIG_POS);
        append_frigate_mesh(&mut carrier_verts, &mut carrier_idxs, FRIGATE_POS);
        self.world_meshes.push(self.upload_mesh(
            &carrier_verts,
            &carrier_idxs,
            self.white_texture_bg.clone(),
            false,
        ));
        self.update_windsocks(210.0, 5.0);
    }

    /// Update live FMS/Airway magenta route & TCAS/VATSIM traffic overlay on the 3D Glass Cockpit ND.
    pub fn set_nd_overlay(&mut self, overlay: NdOverlay) {
        if let Some(panel) = self.aircraft.as_mut().and_then(|a| a.dynamic_panel.as_mut()) {
            panel.nd_overlay = overlay;
        }
    }

    /// Build or clear the glowing green 3D ATC taxi-route guidance ribbon (`Show Taxi Route`).
    pub fn set_active_taxi_route(&mut self, pts: &[Vec3]) {
        if pts.len() < 2 {
            self.active_taxi_route_mesh = None;
            return;
        }
        let mut verts = Vec::new();
        let mut idxs = Vec::new();
        let green = [0.10, 0.96, 0.28, 1.0];
        let half_w = 0.85;
        for seg in pts.windows(2) {
            let a = seg[0] + Vec3::Y * 0.14;
            let b = seg[1] + Vec3::Y * 0.14;
            let d = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
            let len = d.length();
            if len < 0.2 {
                continue;
            }
            let right = Vec3::new(-d.z / len, 0.0, d.x / len) * half_w;
            push_quad(
                &mut verts,
                &mut idxs,
                a - right,
                a + right,
                b + right,
                b - right,
                green,
            );
        }
        if verts.is_empty() {
            self.active_taxi_route_mesh = None;
        } else {
            self.active_taxi_route_mesh = Some(self.upload_mesh(
                &verts,
                &idxs,
                self.white_texture_bg.clone(),
                false,
            ));
        }
    }

    /// Reorient & inflate all airport 3D windsocks according to live wind direction & speed.
    pub fn update_windsocks(&mut self, wind_from_deg: f32, wind_speed_mps: f32) {
        if self.windsock_positions.is_empty() {
            self.windsock_mesh = None;
            return;
        }
        let to_rad = (wind_from_deg + 180.0).to_radians();
        let dir = Vec3::new(to_rad.sin(), 0.0, -to_rad.cos()).normalize_or_zero();
        let right = Vec3::new(-dir.z, 0.0, dir.x);
        let inflation = (wind_speed_mps / 7.5).clamp(0.15, 1.0);
        let sock_len = 2.6 * (0.55 + 0.45 * inflation);
        let droop_y = (1.0 - inflation) * 1.1;

        let mut verts = Vec::new();
        let mut idxs = Vec::new();
        for &p in &self.windsock_positions {
            let base = p + Vec3::Y * 4.35;
            let tip = base + dir * sock_len - Vec3::Y * droop_y;
            let ring = [
                base - right * 0.34,
                tip - right * 0.20,
                tip + right * 0.20,
                base + right * 0.34,
            ];
            let v0 = verts.len();
            append_extruded_facade(&mut verts, &mut idxs, &ring, 0.52 * inflation.max(0.45), 0);
            for v in &mut verts[v0..] {
                v.color = [0.98, 0.38, 0.06, 1.0];
            }
        }
        self.windsock_mesh = Some(self.upload_mesh(
            &verts,
            &idxs,
            self.white_texture_bg.clone(),
            false,
        ));
    }

    /// Update batched 3D shaded airliner/GA meshes & HDR nav/beacon lights for AI, VATSIM & XPLM traffic.
    pub fn set_traffic_aircraft(&mut self, list: &[TrafficAircraftInstance]) {
        if list.is_empty() {
            self.traffic_mesh = None;
            self.traffic_lights.clear();
            return;
        }
        let (verts, idxs, lights) = build_traffic_aircraft_geometry(list);
        self.traffic_lights = lights;
        if verts.is_empty() {
            self.traffic_mesh = None;
        } else {
            self.traffic_mesh = Some(self.upload_mesh(
                &verts,
                &idxs,
                self.white_texture_bg.clone(),
                false,
            ));
        }
    }

    /// Append warm-amber DSF highway streetlights & animated moving 3D cars (white headlights + red taillights).
    pub fn append_night_highway_lights_and_cars(
        &self,
        lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
        aircraft_pos: Vec3,
        time_of_day_hours: f32,
        time_sec: f32,
    ) {
        append_highway_lights_for_segments(
            lines,
            &self.road_segments,
            aircraft_pos,
            time_of_day_hours,
            time_sec,
        );
    }

    /// Update 3D ambient world actors (drifting Hot-Air Balloons & Puget Sound Ferries).
    pub fn set_ambient_world_actors(&mut self, actors: &[AmbientWorldActor]) {
        if actors.is_empty() {
            self.ambient_actors_mesh = None;
            return;
        }
        let (verts, idxs) = build_ambient_actors_geometry(actors);
        if verts.is_empty() {
            self.ambient_actors_mesh = None;
        } else {
            self.ambient_actors_mesh = Some(self.upload_mesh(
                &verts,
                &idxs,
                self.white_texture_bg.clone(),
                false,
            ));
        }
    }

    /// Update 3D Ground Service Vehicles (Pushback Tug, Articulated Jetway, GPU Cart) around the aircraft.
    pub fn set_ground_services(&mut self, gs: Option<&GroundServiceVisuals>) {
        let Some(gs) = gs else {
            self.ground_services_mesh = None;
            return;
        };
        let (verts, idxs) = build_ground_services_geometry(gs);
        if verts.is_empty() {
            self.ground_services_mesh = None;
        } else {
            self.ground_services_mesh = Some(self.upload_mesh(
                &verts,
                &idxs,
                self.white_texture_bg.clone(),
                false,
            ));
        }
    }

    /// Rebuild only the DSF terrain mesh (`world_meshes[0]`) centered around `(center_x, center_z)`
    /// as the aircraft flies across the world or loads new 1°×1° DSF tiles.
    pub fn update_terrain_around(&mut self, scene: &RunwayScene, center_x: f32, center_z: f32) {
        self.terrain_center_xz = (center_x, center_z);
        if self.world_meshes.is_empty() || !scene.has_any_dsf() {
            return;
        }
        let textured = !Arc::ptr_eq(&self.terrain_tex_bg, &self.white_texture_bg);
        let (g_verts, g_idxs) =
            build_dsf_terrain_mesh(scene, center_x, center_z, 16_000.0, 140, textured);
        self.world_meshes[0] =
            self.upload_mesh(&g_verts, &g_idxs, self.terrain_tex_bg.clone(), false);
    }

    /// Load deduplicated 3D scenery `.obj` buildings & landmarks from overlay `.dsf` tiles
    /// within `max_radius_m` of the airport origin, resolving virtual `lib/...` paths via `library`.
    pub fn load_scenery_objects(
        &mut self,
        scene: &RunwayScene,
        xplane_dir: &Path,
        library: &SceneryLibrary,
        max_radius_m: f32,
        max_instances: usize,
    ) -> usize {
        self.scenery_meshes.clear();
        self.scenery_instances.clear();

        let overlays = find_overlay_dsfs(
            xplane_dir,
            scene.projection.origin_lat_deg,
            scene.projection.origin_lon_deg,
        );
        if overlays.is_empty() {
            return 0;
        }

        let mut path_to_mesh: std::collections::HashMap<std::path::PathBuf, usize> =
            std::collections::HashMap::new();
        let mut tex_cache: std::collections::HashMap<std::path::PathBuf, Arc<wgpu::BindGroup>> =
            std::collections::HashMap::new();

        for (pack_dir, tile) in &overlays {
            for pl in &tile.placements {
                if self.scenery_instances.len() >= max_instances {
                    break;
                }
                if !pl.object_path.to_ascii_lowercase().ends_with(".obj") {
                    continue;
                }
                let local_xz =
                    scene
                        .projection
                        .latlon_to_local(pl.lat_deg, pl.lon_deg, scene.elevation_m);
                let dist = (local_xz.x * local_xz.x + local_xz.z * local_xz.z).sqrt();
                if dist > max_radius_m {
                    continue;
                }
                let Some(phys_path) = library.resolve(&pl.object_path, Some(pack_dir)) else {
                    continue;
                };

                let mesh_idx = if let Some(&idx) = path_to_mesh.get(&phys_path) {
                    idx
                } else {
                    let Ok(model) = Obj8Model::from_file(&phys_path) else {
                        continue;
                    };
                    if model.vertices.is_empty() || model.indices.is_empty() {
                        continue;
                    }
                    let obj_parent = phys_path.parent().unwrap_or(pack_dir);
                    let search_dirs = [obj_parent.to_path_buf(), pack_dir.to_path_buf()];
                    let lit_path = model
                        .texture_lit
                        .as_deref()
                        .and_then(|ln| find_texture_with_ext_fallback(&search_dirs, ln));
                    let tex_bg = model
                        .texture
                        .as_deref()
                        .and_then(|tname| {
                            let tpath = find_texture_with_ext_fallback(&search_dirs, tname)?;
                            if let Some(cached) = tex_cache.get(&tpath) {
                                return Some(cached.clone());
                            }
                            let bg = Arc::new(load_image_texture_bg(
                                &self.device,
                                &self.queue,
                                &self.texture_bind_group_layout,
                                &self.sampler,
                                &self.black_lit_view,
                                &self.flat_normal_view,
                                &tpath,
                                lit_path.as_deref(),
                                None,
                            )?);
                            tex_cache.insert(tpath, bg.clone());
                            Some(bg)
                        })
                        .unwrap_or_else(|| self.white_texture_bg.clone());

                    let verts: Vec<Vertex> = model
                        .vertices
                        .iter()
                        .map(|v| Vertex {
                            position: v.position,
                            normal: v.normal,
                            uv: v.uv,
                            color: [1.0, 1.0, 1.0, 1.0],
                        })
                        .collect();
                    let gpu_mesh = self.upload_mesh(&verts, &model.indices, tex_bg, false);
                    let idx = self.scenery_meshes.len();
                    self.scenery_meshes.push(gpu_mesh);
                    path_to_mesh.insert(phys_path, idx);
                    idx
                };

                let ground_y = scene.sample_ground_y_local(local_xz.x, local_xz.z);
                let pos = Vec3::new(local_xz.x, ground_y, local_xz.z);
                let rot = Quat::from_rotation_y(-pl.heading_deg.to_radians());
                self.scenery_instances.push(SceneryInstance {
                    mesh_idx,
                    transform: Mat4::from_rotation_translation(rot, pos),
                });
            }
        }

        // Also extrude 3D `.fac` facade buildings from overlay DSF POLY records
        // Skip airport perimeter fences (`fence.fac` / `wall` / `barrier`) and non-building giant rings (>900m perimeter)
        let mut fac_verts: Vec<Vertex> = Vec::new();
        let mut fac_idxs: Vec<u32> = Vec::new();
        let mut fac_count = 0usize;
        for (_pack_dir, tile) in &overlays {
            for poly in &tile.polygon_placements {
                let def_lower = poly.def_path.to_ascii_lowercase();
                if !def_lower.ends_with(".fac")
                    || def_lower.contains("fence")
                    || def_lower.contains("wall")
                    || def_lower.contains("barrier")
                    || def_lower.contains("hedge")
                {
                    continue;
                }
                let Some(ring) = poly.rings.first() else {
                    continue;
                };
                if ring.len() < 3 {
                    continue;
                }
                let pts: Vec<Vec3> = ring
                    .iter()
                    .map(|&(lat, lon)| {
                        let p = scene
                            .projection
                            .latlon_to_local(lat, lon, scene.elevation_m);
                        let gy = scene.sample_ground_y_local(p.x, p.z);
                        Vec3::new(p.x, gy, p.z)
                    })
                    .collect();
                let perimeter: f32 = pts
                    .windows(2)
                    .map(|w| (w[1] - w[0]).length())
                    .sum();
                if perimeter > 900.0 || poly.param < 4 {
                    continue;
                }
                let center = pts.iter().copied().sum::<Vec3>() / (pts.len() as f32);
                if (center.x * center.x + center.z * center.z).sqrt() > max_radius_m {
                    continue;
                }
                let height_m = (poly.param as f32).clamp(6.0, 55.0);
                append_extruded_facade(&mut fac_verts, &mut fac_idxs, &pts, height_m, fac_count);
                fac_count += 1;
            }
        }
        if !fac_verts.is_empty() {
            let fac_bg = load_image_texture_bg(
                &self.device,
                &self.queue,
                &self.texture_bind_group_layout,
                &self.sampler,
                &self.black_lit_view,
                &self.flat_normal_view,
                &xplane_dir.join("Resources/default scenery/1000 autogen/US/urban_high/textures/LES_res_ALB.dds"),
                Some(&xplane_dir.join("Resources/default scenery/1000 autogen/US/urban_high/textures/LES_res_LIT.dds")),
                None,
            )
            .map(Arc::new)
            .unwrap_or_else(|| self.white_texture_bg.clone());
            let mesh_idx = self.scenery_meshes.len();
            self.scenery_meshes
                .push(self.upload_mesh(&fac_verts, &fac_idxs, fac_bg, false));
            self.scenery_instances.push(SceneryInstance {
                mesh_idx,
                transform: Mat4::IDENTITY,
            });
        }

        // Load real 3D DSF road ribbons + dense textured 3D autogen city districts (high-rises & suburban)
        let road_segs = self.load_dsf_road_network(scene, &overlays, xplane_dir);
        let city_buildings = self.load_urban_autogen_city(scene, xplane_dir);

        // Load 4,500+ 3D cross-billboard forests from real X-Plane 10 `.for` + `treeset_e.png`
        let tree_count = self.load_forest_trees(scene, xplane_dir);

        // Load volumetric 3D cumulus clouds from real X-Plane 10 `cloud_puff0.png`
        self.load_volumetric_clouds(xplane_dir, 0.55, 1150.0);

        log::info!(
            "Loaded {} 3D scenery instances ({} unique meshes, {} .fac + {} autogen buildings, {} road segs, {} .for trees) around {}",
            self.scenery_instances.len(),
            self.scenery_meshes.len(),
            fac_count,
            city_buildings,
            road_segs,
            tree_count,
            scene.airport_icao
        );
        self.scenery_instances.len()
    }

    fn load_dsf_road_network(
        &mut self,
        scene: &RunwayScene,
        overlays: &[(std::path::PathBuf, xpl_formats::DsfTile)],
        xplane_dir: &Path,
    ) -> usize {
        let mut verts: Vec<Vertex> = Vec::new();
        let mut idxs: Vec<u32> = Vec::new();
        let mut seg_count = 0usize;

        let mut emit_chain = |points: &[(f64, f64)], half_w: f32| {
            let mut prev: Option<Vec3> = None;
            for &(lat, lon) in points {
                let p = scene
                    .projection
                    .latlon_to_local(lat, lon, scene.elevation_m);
                if (p.x * p.x + p.z * p.z).sqrt() > 6500.0 {
                    prev = None;
                    continue;
                }
                let gy = scene.sample_ground_y_local(p.x, p.z);
                let cur = Vec3::new(p.x, gy + 0.14, p.z);
                if let Some(a) = prev {
                    let edge = Vec3::new(cur.x - a.x, 0.0, cur.z - a.z);
                    let len = edge.length();
                    if len > 2.0 && len < 600.0 && seg_count < 4500 {
                        let right = Vec3::new(-edge.z / len, 0.0, edge.x / len) * half_w;
                        let base = verts.len() as u32;
                        let col = [0.28, 0.29, 0.31, 1.0];
                        for (pt, uv) in [
                            (a - right, [0.0, 0.0]),
                            (a + right, [1.0, 0.0]),
                            (cur + right, [1.0, len / 24.0]),
                            (cur - right, [0.0, len / 24.0]),
                        ] {
                            verts.push(Vertex {
                                position: pt.to_array(),
                                normal: [0.0, 1.0, 0.0],
                                uv,
                                color: col,
                            });
                        }
                        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                        seg_count += 1;
                    }
                }
                prev = Some(cur);
            }
        };

        for tile in scene.dsf_tiles.values() {
            for chain in &tile.road_chains {
                let hw = if chain.subtype < 20 { 8.5 } else { 5.5 };
                emit_chain(&chain.points, hw);
            }
        }
        for (_, tile) in overlays {
            for chain in &tile.road_chains {
                let hw = if chain.subtype < 20 { 8.5 } else { 5.5 };
                emit_chain(&chain.points, hw);
            }
        }

        // Also generate realistic arterial highway & city avenue ribbons following DSF terrain
        // around the airport perimeter & urban districts (I-5 / SR-99 / SR-518 corridors)
        self.road_segments.clear();
        let mut emit_local_road = |verts: &mut Vec<Vertex>,
                               idxs: &mut Vec<u32>,
                               seg_count: &mut usize,
                               p0: (f32, f32),
                               p1: (f32, f32),
                               half_w: f32| {
            let steps = 24usize;
            for s in 0..steps {
                let t0 = s as f32 / steps as f32;
                let t1 = (s + 1) as f32 / steps as f32;
                let ax = p0.0 + (p1.0 - p0.0) * t0;
                let az = p0.1 + (p1.1 - p0.1) * t0;
                let bx = p0.0 + (p1.0 - p0.0) * t1;
                let bz = p0.1 + (p1.1 - p0.1) * t1;
                let msl = scene.sample_elevation_msl((ax + bx) * 0.5, (az + bz) * 0.5);
                if msl <= 4.0 {
                    continue;
                }
                let ay = scene.sample_ground_y_local(ax, az) + 0.22;
                let by = scene.sample_ground_y_local(bx, bz) + 0.22;
                let edge = Vec3::new(bx - ax, 0.0, bz - az);
                let len = edge.length().max(1.0);
                let right = Vec3::new(-edge.z / len, 0.0, edge.x / len) * half_w;
                let a = Vec3::new(ax, ay, az);
                let b = Vec3::new(bx, by, bz);
                self.road_segments.push((a, b));
                let base = verts.len() as u32;
                let col = [0.24, 0.25, 0.27, 1.0];
                for (pt, uv) in [
                    (a - right, [0.0, 0.0]),
                    (a + right, [1.0, 0.0]),
                    (b + right, [1.0, len / 22.0]),
                    (b - right, [0.0, len / 22.0]),
                ] {
                    verts.push(Vertex {
                        position: pt.to_array(),
                        normal: [0.0, 1.0, 0.0],
                        uv,
                        color: col,
                    });
                }
                idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                *seg_count += 1;
            }
        };

        // Main N-S highways (east & west of KSEA) + E-W urban avenues
        for &(x0, z0, x1, z1, hw) in &[
            (820.0, -3200.0, 920.0, 3200.0, 14.0),
            (1320.0, -3200.0, 1520.0, 3200.0, 18.0),
            (1950.0, -2800.0, 2050.0, 2800.0, 12.0),
            (-1050.0, -2600.0, -1150.0, 2600.0, 12.0),
            (750.0, -1400.0, 2600.0, -1300.0, 12.0),
            (750.0, -500.0, 2600.0, -450.0, 11.0),
            (750.0, 450.0, 2600.0, 520.0, 11.0),
            (750.0, 1350.0, 2600.0, 1420.0, 12.0),
            (-2200.0, -900.0, -900.0, -850.0, 10.0),
            (-2200.0, 600.0, -900.0, 650.0, 10.0),
        ] {
            emit_local_road(&mut verts, &mut idxs, &mut seg_count, (x0, z0), (x1, z1), hw);
        }

        if !verts.is_empty() {
            let road_bg = load_image_texture_bg(
                &self.device,
                &self.queue,
                &self.texture_bind_group_layout,
                &self.sampler,
                &self.black_lit_view,
                &self.flat_normal_view,
                &xplane_dir.join("Resources/bitmaps/runways/asphalt/rway_pave.dds"),
                None,
                None,
            )
            .map(Arc::new)
            .unwrap_or_else(|| self.white_texture_bg.clone());
            let mesh_idx = self.scenery_meshes.len();
            self.scenery_meshes
                .push(self.upload_mesh(&verts, &idxs, road_bg, false));
            self.scenery_instances.push(SceneryInstance {
                mesh_idx,
                transform: Mat4::IDENTITY,
            });
        }
        seg_count
    }

    /// Generate dense textured urban high-rises & suburban neighborhoods around the airport
    /// using real X-Plane 10 `1000 autogen` day + `*_LIT` night textures.
    fn load_urban_autogen_city(&mut self, scene: &RunwayScene, xplane_dir: &Path) -> usize {
        let styles = [
            (
                "Resources/default scenery/1000 autogen/US/urban_high/textures/HighRise1_ALB.dds",
                "Resources/default scenery/1000 autogen/US/urban_high/textures/HighRise1_LIT.dds",
                22.0_f32,
                82.0_f32,
                16.0_f32,
                28.0_f32,
            ),
            (
                "Resources/default scenery/1000 autogen/US/urban_high/textures/LES_res_ALB.dds",
                "Resources/default scenery/1000 autogen/US/urban_high/textures/LES_res_LIT.dds",
                12.0_f32,
                38.0_f32,
                14.0_f32,
                24.0_f32,
            ),
            (
                "Resources/default scenery/1000 autogen/US/suburban/textures/sub_res_SW_ALB.png",
                "Resources/default scenery/1000 autogen/US/suburban/textures/sub_res_SW_LIT.dds",
                6.0_f32,
                13.0_f32,
                10.0_f32,
                18.0_f32,
            ),
        ];

        let mut batches: Vec<(Vec<Vertex>, Vec<u32>, Arc<wgpu::BindGroup>)> = styles
            .iter()
            .map(|(alb, lit, _, _, _, _)| {
                let bg = load_image_texture_bg(
                    &self.device,
                    &self.queue,
                    &self.texture_bind_group_layout,
                    &self.sampler,
                    &self.black_lit_view,
                    &self.flat_normal_view,
                    &xplane_dir.join(alb),
                    Some(&xplane_dir.join(lit)),
                    None,
                )
                .map(Arc::new)
                .unwrap_or_else(|| self.white_texture_bg.clone());
                (Vec::new(), Vec::new(), bg)
            })
            .collect();

        let mut seed: u64 = 0xC170_2026_1725;
        let mut next_f = || -> f32 {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f32) / (u32::MAX as f32)
        };

        // 4 realistic city clusters around KSEA (East/Tukwila, North-East/Seattle skyline, South-East, West/Burien)
        let hubs = [
            (1450.0_f32, -900.0_f32, 0usize, 110usize, 850.0_f32),
            (1800.0_f32, 1100.0_f32, 1usize, 160usize, 1100.0_f32),
            (-1650.0_f32, -400.0_f32, 1usize, 150usize, 1000.0_f32),
            (1200.0_f32, 200.0_f32, 2usize, 260usize, 1400.0_f32),
            (-1350.0_f32, 900.0_f32, 2usize, 220usize, 1300.0_f32),
        ];

        let mut total = 0usize;
        for &(hx, hz, style_idx, count, spread) in &hubs {
            let (_, _, h_min, h_max, w_min, w_max) = styles[style_idx];
            for _ in 0..count {
                let ang = next_f() * std::f32::consts::TAU;
                let rad = next_f().sqrt() * spread;
                let x = hx + ang.cos() * rad;
                let z = hz + ang.sin() * rad;
                let msl = scene.sample_elevation_msl(x, z);
                if !(8.0..=350.0).contains(&msl) {
                    continue;
                }
                let mut too_close = false;
                for rwy in &scene.runways {
                    if dist_pt_seg_xz(x, z, rwy.end1, rwy.end2) < 520.0 {
                        too_close = true;
                        break;
                    }
                }
                if too_close {
                    continue;
                }
                let gy = scene.sample_ground_y_local(x, z);
                let hw = (w_min + next_f() * (w_max - w_min)) * 0.5;
                let hd = (w_min + next_f() * (w_max - w_min)) * 0.5;
                let h = h_min + next_f() * (h_max - h_min);
                let yaw = (next_f() * 4.0).floor() * std::f32::consts::FRAC_PI_2;
                let c = yaw.cos();
                let s = yaw.sin();
                let rot = |lx: f32, lz: f32| Vec3::new(x + lx * c - lz * s, gy - 0.5, z + lx * s + lz * c);
                let ring = [rot(-hw, -hd), rot(hw, -hd), rot(hw, hd), rot(-hw, hd)];
                let (ref mut v, ref mut i, _) = batches[style_idx];
                append_extruded_facade(v, i, &ring, h, total);
                total += 1;
            }
        }

        for (verts, idxs, bg) in batches {
            if !verts.is_empty() {
                let mesh_idx = self.scenery_meshes.len();
                self.scenery_meshes
                    .push(self.upload_mesh(&verts, &idxs, bg, false));
                self.scenery_instances.push(SceneryInstance {
                    mesh_idx,
                    transform: Mat4::IDENTITY,
                });
            }
        }
        total
    }

    fn load_forest_trees(&mut self, scene: &RunwayScene, xplane_dir: &Path) -> usize {
        let for_dir = xplane_dir.join("Resources/default scenery/1000 forests");
        let for_path = for_dir.join("broad_cld_wet.for");
        let Ok(fdef) = ForestDef::from_file(&for_path) else {
            return 0;
        };
        if fdef.trees.is_empty() {
            return 0;
        }
        let Some(tex_name) = fdef.texture.as_deref() else {
            return 0;
        };
        let tex_path = for_dir.join(tex_name);
        let Some(tex_bg) = load_image_texture_bg(
            &self.device,
            &self.queue,
            &self.texture_bind_group_layout,
            &self.sampler,
            &self.black_lit_view,
            &self.flat_normal_view,
            &tex_path,
            None,
            None,
        )
        .map(Arc::new) else {
            return 0;
        };

        let mut verts: Vec<Vertex> = Vec::new();
        let mut idxs: Vec<u32> = Vec::new();
        let mut count = 0usize;

        // Deterministic forest groves on green terrain hills (MSL 12m..450m) outside airport runways
        let mut seed: u64 = 0x5EED_CAFE_1725;
        let mut next_f = || -> f32 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f32) / (u32::MAX as f32)
        };

        for _ in 0..8500 {
            if count >= 4500 {
                break;
            }
            let angle = next_f() * std::f32::consts::TAU;
            let radius = 580.0 + next_f().sqrt() * 5400.0;
            let x = angle.cos() * radius;
            let z = angle.sin() * radius;
            let msl = scene.sample_elevation_msl(x, z);
            // Skip water (< 8m MSL) and high alpine rock (> 500m MSL)
            if !(8.0..=500.0).contains(&msl) {
                continue;
            }
            // Keep clear of all runways + 260m buffer
            let mut near_rwy = false;
            for rwy in &scene.runways {
                let d = dist_pt_seg_xz(x, z, rwy.end1, rwy.end2);
                if d < 260.0 {
                    near_rwy = true;
                    break;
                }
            }
            if near_rwy {
                continue;
            }

            let gy = scene.sample_ground_y_local(x, z);
            let spec = fdef.trees[(count + (next_f() * 100.0) as usize) % fdef.trees.len()];
            let h = spec.height_min_m + next_f() * (spec.height_max_m - spec.height_min_m);
            let hw = h * spec.width_ratio * 0.55;
            let yaw = next_f() * std::f32::consts::PI;

            // Two crossed quads per tree
            for k in 0..2 {
                let a = yaw + (k as f32) * std::f32::consts::FRAC_PI_2;
                let dx = a.cos() * hw;
                let dz = a.sin() * hw;
                let base = verts.len() as u32;
                let col = [0.85, 0.90, 0.82, 1.0];
                let p0 = [x - dx, gy - 0.3, z - dz];
                let p1 = [x + dx, gy - 0.3, z + dz];
                let p2 = [x + dx, gy + h, z + dz];
                let p3 = [x - dx, gy + h, z - dz];
                verts.push(Vertex { position: p0, normal: [0.0, 1.0, 0.0], uv: [spec.u0, spec.v1], color: col });
                verts.push(Vertex { position: p1, normal: [0.0, 1.0, 0.0], uv: [spec.u1, spec.v1], color: col });
                verts.push(Vertex { position: p2, normal: [0.0, 1.0, 0.0], uv: [spec.u1, spec.v0], color: col });
                verts.push(Vertex { position: p3, normal: [0.0, 1.0, 0.0], uv: [spec.u0, spec.v0], color: col });
                idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            }
            count += 1;
        }

        if !verts.is_empty() {
            let mesh_idx = self.scenery_meshes.len();
            self.scenery_meshes
                .push(self.upload_mesh(&verts, &idxs, tex_bg, false));
            self.scenery_instances.push(SceneryInstance {
                mesh_idx,
                transform: Mat4::IDENTITY,
            });
        }
        count
    }

    /// Generate a volumetric 3D cumulus cloud layer using X-Plane 10's `cloud_puff0.png`.
    pub fn load_volumetric_clouds(&mut self, xplane_dir: &Path, coverage: f32, base_alt_m: f32) {
        if coverage <= 0.02 {
            return;
        }
        let puff_path = xplane_dir.join("Resources/bitmaps/world/clouds/cloud_puff0.png");
        let Some(tex_bg) = load_image_texture_bg(
            &self.device,
            &self.queue,
            &self.texture_bind_group_layout,
            &self.sampler,
            &self.black_lit_view,
            &self.flat_normal_view,
            &puff_path,
            None,
            None,
        )
        .map(Arc::new) else {
            return;
        };

        let mut verts: Vec<Vertex> = Vec::new();
        let mut idxs: Vec<u32> = Vec::new();
        let mut seed: u64 = 0x00C1_0D5E_ED42;
        let mut next_f = || -> f32 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f32) / (u32::MAX as f32)
        };

        let num_clusters = (coverage.clamp(0.0, 1.0) * 68.0) as usize;
        for c_idx in 0..num_clusters {
            let angle = next_f() * std::f32::consts::TAU;
            let dist = 1400.0 + next_f().sqrt() * 11_500.0;
            let cx = angle.cos() * dist;
            let cz = angle.sin() * dist;
            // Two distinct volumetric decks: main cumulus layer + higher altocumulus/cirrus deck
            let is_high_deck = c_idx % 4 == 0;
            let cy = if is_high_deck {
                base_alt_m + 1450.0 + next_f() * 650.0
            } else {
                base_alt_m + next_f() * 420.0
            };

            let puffs = if is_high_deck { 5 } else { 9 };
            for p_idx in 0..puffs {
                let ox = (next_f() - 0.5) * if is_high_deck { 780.0 } else { 540.0 };
                let oy = (next_f() - 0.35) * if is_high_deck { 90.0 } else { 220.0 };
                let oz = (next_f() - 0.5) * if is_high_deck { 780.0 } else { 540.0 };
                let w = if is_high_deck {
                    440.0 + next_f() * 320.0
                } else {
                    290.0 + next_f() * 260.0
                };
                let h = if is_high_deck {
                    110.0 + next_f() * 90.0
                } else {
                    175.0 + next_f() * 145.0
                };
                let yaw = next_f() * std::f32::consts::PI;
                // Volumetric vertical self-shading: sunlit bright tops, cool grey shadowed bases
                let top_factor = ((oy + 110.0) / 240.0).clamp(0.0, 1.0);
                let shade = 0.74 + top_factor * 0.26;
                let col = [shade, shade * 1.01, (shade * 1.04).min(1.0), if is_high_deck { 0.52 } else { 0.78 }];
                // cloud_puff0.png is a 4x4 sprite atlas of individual cumulus puffs
                let cell = (p_idx + (next_f() * 16.0) as usize) % 16;
                let u0 = (cell % 4) as f32 * 0.25;
                let v0 = (cell / 4) as f32 * 0.25;
                let u1 = u0 + 0.25;
                let v1 = v0 + 0.25;

                for k in 0..2 {
                    let a = yaw + (k as f32) * std::f32::consts::FRAC_PI_2;
                    let dx = a.cos() * w;
                    let dz = a.sin() * w;
                    let px = cx + ox;
                    let py = cy + oy;
                    let pz = cz + oz;
                    let base = verts.len() as u32;
                    verts.push(Vertex { position: [px - dx, py - h, pz - dz], normal: [0.0, 1.0, 0.0], uv: [u0, v1], color: col });
                    verts.push(Vertex { position: [px + dx, py - h, pz + dz], normal: [0.0, 1.0, 0.0], uv: [u1, v1], color: col });
                    verts.push(Vertex { position: [px + dx, py + h, pz + dz], normal: [0.0, 1.0, 0.0], uv: [u1, v0], color: col });
                    verts.push(Vertex { position: [px - dx, py + h, pz - dz], normal: [0.0, 1.0, 0.0], uv: [u0, v0], color: col });
                    idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }

        if !verts.is_empty() {
            let mesh_idx = self.scenery_meshes.len();
            self.scenery_meshes
                .push(self.upload_mesh(&verts, &idxs, tex_bg, true));
            self.scenery_instances.push(SceneryInstance {
                mesh_idx,
                transform: Mat4::IDENTITY,
            });
        }
    }

    pub fn load_aircraft(&mut self, acf: &AcfAircraft, aircraft_dir: &Path) {
        self.load_aircraft_with_livery(acf, aircraft_dir, None);
    }

    pub fn load_aircraft_with_livery(
        &mut self,
        acf: &AcfAircraft,
        aircraft_dir: &Path,
        livery: Option<&str>,
    ) {
        let mut parts = Vec::new();
        let objects_dir = if aircraft_dir.join("objects").is_dir() {
            aircraft_dir.join("objects")
        } else if aircraft_dir.join("Objects").is_dir() {
            aircraft_dir.join("Objects")
        } else {
            aircraft_dir.join("objects")
        };
        let livery_dir = livery
            .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("default"))
            .map(|l| aircraft_dir.join("liveries").join(l));

        for obj_ref in &acf.attached_objs {
            let obj_path = if objects_dir.join(&obj_ref.filename).is_file() {
                objects_dir.join(&obj_ref.filename)
            } else if aircraft_dir.join(&obj_ref.filename).is_file() {
                aircraft_dir.join(&obj_ref.filename)
            } else {
                continue;
            };
            let obj_parent = obj_path.parent().unwrap_or(&objects_dir);
            let Ok(model) = Obj8Model::from_file(&obj_path) else {
                log::warn!("Failed to parse OBJ8 {:?}", obj_path);
                continue;
            };

            let lower_obj = obj_ref.filename.to_ascii_lowercase();
            if lower_obj.contains("display_tint")
                || lower_obj.contains("screen_dirt")
                || lower_obj.contains("_hud")
                || lower_obj.contains("cockpit_pilots")
                || lower_obj.contains("jdcopilot")
            {
                continue;
            }
            let transparent = lower_obj.contains("glass")
                || lower_obj.contains("prop")
                || lower_obj.contains("window");

            let tex_bg = model
                .texture
                .as_deref()
                .and_then(|tex_name| {
                    let mut search_dirs = Vec::new();
                    if let Some(ref ld) = livery_dir {
                        if let Ok(rel_sub) = obj_parent.strip_prefix(&objects_dir) {
                            if !rel_sub.as_os_str().is_empty() {
                                search_dirs.push(ld.join("objects").join(rel_sub));
                                search_dirs.push(ld.join("Objects").join(rel_sub));
                            }
                        }
                        search_dirs.push(ld.join("objects"));
                        search_dirs.push(ld.join("Objects"));
                        search_dirs.push(ld.clone());
                    }
                    search_dirs.push(obj_parent.to_path_buf());
                    search_dirs.push(objects_dir.clone());
                    search_dirs.push(aircraft_dir.to_path_buf());

                    let candidate = find_texture_with_ext_fallback(&search_dirs, tex_name)?;
                    let lit_candidate = model
                        .texture_lit
                        .as_deref()
                        .and_then(|ln| find_texture_with_ext_fallback(&search_dirs, ln));
                    let nml_candidate = model
                        .texture_normal
                        .as_deref()
                        .and_then(|nn| find_texture_with_ext_fallback(&search_dirs, nn));
                    load_image_texture_bg_pbr(
                        &self.device,
                        &self.queue,
                        &self.texture_bind_group_layout,
                        &self.sampler,
                        &self.black_lit_view,
                        &self.flat_normal_view,
                        &candidate,
                        lit_candidate.as_deref(),
                        nml_candidate.as_deref(),
                        model.normal_metalness,
                    )
                    .map(Arc::new)
                })
                .unwrap_or_else(|| self.white_texture_bg.clone());

            let verts: Vec<Vertex> = model
                .vertices
                .iter()
                .map(|v| Vertex {
                    position: v.position,
                    normal: v.normal,
                    uv: v.uv,
                    color: [1.0, 1.0, 1.0, if transparent { 0.72 } else { 1.0 }],
                })
                .collect();

            let mesh = self.upload_mesh(&verts, &model.indices, tex_bg, transparent);
            parts.push(Obj8RenderPart {
                name: obj_ref.filename.clone(),
                model,
                mesh,
                offset_rel_cg: obj_ref.offset_m - acf.cg_m,
                visibility: Obj8Visibility::from_filename(&obj_ref.filename),
            });
        }

        // Also load the aircraft's root 3D cockpit OBJ(s): *_cockpit_INN.obj (InteriorOnly),
        // *_cockpit_OUT.obj (ExteriorOnly with 3D pilot), and *_cockpit.obj (Always).
        if let Ok(entries) = std::fs::read_dir(aircraft_dir) {
            let mut cockpit_files: Vec<std::path::PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|s| s.to_str())
                        .map(|f| {
                            let lower = f.to_ascii_lowercase();
                            lower.ends_with("_cockpit.obj")
                                || lower.ends_with("_cockpit_inn.obj")
                                || lower.ends_with("_cockpit_out.obj")
                                || lower == "cockpit.obj"
                        })
                        .unwrap_or(false)
                })
                .collect();
            cockpit_files.sort();
            for p in cockpit_files {
                let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if true {
                    if let Ok(model) = Obj8Model::from_file(&p) {
                        let tex_bg = model
                            .texture
                            .as_deref()
                            .and_then(|tex_name| {
                                let candidate = [
                                    aircraft_dir.join(tex_name),
                                    objects_dir.join(tex_name),
                                ]
                                .into_iter()
                                .find(|c| c.is_file())?;
                                let lit_candidate = model.texture_lit.as_deref().and_then(|ln| {
                                    [aircraft_dir.join(ln), objects_dir.join(ln)]
                                        .into_iter()
                                        .find(|c| c.is_file())
                                });
                                let nml_candidate = model.texture_normal.as_deref().and_then(|nn| {
                                    [aircraft_dir.join(nn), objects_dir.join(nn)]
                                        .into_iter()
                                        .find(|c| c.is_file())
                                });
                                load_image_texture_bg_pbr(
                                    &self.device,
                                    &self.queue,
                                    &self.texture_bind_group_layout,
                                    &self.sampler,
                                    &self.black_lit_view,
                                    &self.flat_normal_view,
                                    &candidate,
                                    lit_candidate.as_deref(),
                                    nml_candidate.as_deref(),
                                    model.normal_metalness,
                                )
                                .map(Arc::new)
                            })
                            .unwrap_or_else(|| self.white_texture_bg.clone());

                        let verts: Vec<Vertex> = model
                            .vertices
                            .iter()
                            .map(|v| Vertex {
                                position: v.position,
                                normal: v.normal,
                                uv: v.uv,
                                color: [1.0, 1.0, 1.0, 1.0],
                            })
                            .collect();
                        let mesh = self.upload_mesh(&verts, &model.indices, tex_bg, false);
                        parts.push(Obj8RenderPart {
                            name: fname.to_string(),
                            model,
                            mesh,
                            offset_rel_cg: -acf.cg_m,
                            visibility: Obj8Visibility::from_filename(fname),
                        });
                    }
                }
            }
        }

        // Load 1:1 X-Plane 10 dynamic 3D cockpit instrument panel compositor
        let xplane_root = aircraft_dir
            .ancestors()
            .find(|a| a.join("Resources/bitmaps/cockpit").is_dir())
            .unwrap_or(aircraft_dir);
        let dynamic_panel = DynamicCockpitPanel::load(
            &self.device,
            &self.queue,
            &self.texture_bind_group_layout,
            &self.sampler,
            &self.flat_normal_view,
            acf,
            aircraft_dir,
            xplane_root,
        );

        log::info!(
            "Loaded {} OBJ8 parts for {} (dynamic_panel={})",
            parts.len(),
            acf.name,
            dynamic_panel.is_some()
        );
        self.aircraft = Some(AircraftRenderable {
            parts,
            dynamic_panel,
        });
    }

    /// Return all unique interactive manipulators across all loaded OBJ8 parts (e.g. *_cockpit.obj).
    pub fn list_cockpit_manipulators(&self) -> Vec<Obj8Manipulator> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        if let Some(acf) = &self.aircraft {
            for part in &acf.parts {
                for m in part.model.list_manipulators() {
                    if let Some(key) = m.primary_dataref() {
                        if seen.insert(key.to_string()) {
                            out.push(m);
                        }
                    }
                }
            }
        }
        out
    }

    /// Cast a ray from screen pixel `(px, py)` against all interactive 3D cockpit manipulators.
    #[allow(clippy::too_many_arguments)]
    pub fn pick_cockpit_manipulator(
        &self,
        px: f32,
        py: f32,
        camera_pos: Vec3,
        camera_target: Vec3,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
    ) -> Option<(f32, Obj8Manipulator)> {
        let acf = self.aircraft.as_ref()?;
        let w = self.config.width.max(1) as f32;
        let h = self.config.height.max(1) as f32;
        let ndc_x = (2.0 * px / w) - 1.0;
        let ndc_y = 1.0 - (2.0 * py / h);

        let proj = Mat4::perspective_rh(
            self.fov_deg.clamp(28.0, 95.0).to_radians(),
            w / h,
            0.25,
            45_000.0,
        );
        let view = Mat4::look_at_rh(camera_pos, camera_target, Vec3::Y);
        let inv_vp = (proj * view).inverse();

        let near_w = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
        let far_w = inv_vp * glam::Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
        let ray_orig = near_w.truncate() / near_w.w.max(1e-6);
        let ray_end = far_w.truncate() / far_w.w.max(1e-6);
        let ray_dir = (ray_end - ray_orig).normalize_or_zero();

        let acf_world = Mat4::from_rotation_translation(aircraft_rot, aircraft_pos);
        let mut best: Option<(f32, Obj8Manipulator)> = None;

        for part in &acf.parts {
            let part_base = acf_world * Mat4::from_translation(part.offset_rel_cg);
            let draws = part
                .model
                .evaluate_draws_with_manipulators(|dr| datarefs.get(dr));
            for (anim_mat, offset, count, manip_opt) in draws {
                let Some(manip) = manip_opt else {
                    continue;
                };
                let world_mat = part_base * anim_mat;
                let inv_mat = world_mat.inverse();
                let local_orig = inv_mat.transform_point3(ray_orig);
                let local_dir = inv_mat.transform_vector3(ray_dir).normalize_or_zero();

                let start = offset as usize;
                let end = (start + count as usize).min(part.model.indices.len());
                for tri in part.model.indices[start..end].chunks_exact(3) {
                    let v0 = Vec3::from(part.model.vertices[tri[0] as usize].position);
                    let v1 = Vec3::from(part.model.vertices[tri[1] as usize].position);
                    let v2 = Vec3::from(part.model.vertices[tri[2] as usize].position);
                    if let Some(t_local) = ray_triangle_intersect(local_orig, local_dir, v0, v1, v2) {
                        let hit_world = world_mat.transform_point3(local_orig + local_dir * t_local);
                        let dist = (hit_world - ray_orig).length();
                        if dist < 8.0 && best.as_ref().map(|(d, _)| dist < *d).unwrap_or(true) {
                            best = Some((dist, manip.clone()));
                        }
                    }
                }
            }
        }
        best
    }

    /// Collect X-Plane 1:1 green wireframe bounding boxes around all clickable 3D cockpit manipulators.
    pub fn collect_click_region_lines(
        &self,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
        out_lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    ) {
        let Some(acf) = self.aircraft.as_ref() else {
            return;
        };
        let acf_world = Mat4::from_rotation_translation(aircraft_rot, aircraft_pos);
        let green = [0.15, 1.0, 0.35, 0.85];
        for part in &acf.parts {
            let part_base = acf_world * Mat4::from_translation(part.offset_rel_cg);
            for (anim_mat, offset, count, manip_opt) in
                part.model.evaluate_draws_with_manipulators(|dr| datarefs.get(dr))
            {
                if manip_opt.is_none() || count == 0 {
                    continue;
                }
                let world_mat = part_base * anim_mat;
                let start = offset as usize;
                let end = (start + count as usize).min(part.model.indices.len());
                let mut bmin = Vec3::splat(f32::INFINITY);
                let mut bmax = Vec3::splat(f32::NEG_INFINITY);
                for &idx in &part.model.indices[start..end] {
                    if let Some(v) = part.model.vertices.get(idx as usize) {
                        let p = Vec3::from(v.position);
                        bmin = bmin.min(p);
                        bmax = bmax.max(p);
                    }
                }
                if !bmin.is_finite() || !bmax.is_finite() {
                    continue;
                }
                let c = [
                    world_mat.transform_point3(Vec3::new(bmin.x, bmin.y, bmin.z)),
                    world_mat.transform_point3(Vec3::new(bmax.x, bmin.y, bmin.z)),
                    world_mat.transform_point3(Vec3::new(bmax.x, bmax.y, bmin.z)),
                    world_mat.transform_point3(Vec3::new(bmin.x, bmax.y, bmin.z)),
                    world_mat.transform_point3(Vec3::new(bmin.x, bmin.y, bmax.z)),
                    world_mat.transform_point3(Vec3::new(bmax.x, bmin.y, bmax.z)),
                    world_mat.transform_point3(Vec3::new(bmax.x, bmax.y, bmax.z)),
                    world_mat.transform_point3(Vec3::new(bmin.x, bmax.y, bmax.z)),
                ];
                for &(i, j) in &[
                    (0, 1), (1, 2), (2, 3), (3, 0),
                    (4, 5), (5, 6), (6, 7), (7, 4),
                    (0, 4), (1, 5), (2, 6), (3, 7),
                ] {
                    out_lines.push((c[i], c[j], green));
                }
            }
        }
    }

    fn upload_mesh(
        &self,
        vertices: &[Vertex],
        indices: &[u32],
        texture_bind_group: Arc<wgpu::BindGroup>,
        transparent: bool,
    ) -> GpuMesh {
        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh_vb"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let index_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh_ib"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            });
        GpuMesh {
            vertex_buffer,
            index_buffer,
            num_indices: indices.len() as u32,
            texture_bind_group,
            transparent,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_frame(
        &mut self,
        output_view: &wgpu::TextureView,
        egui_view: &wgpu::TextureView,
        camera_pos: Vec3,
        camera_target: Vec3,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
        time_of_day_hours: f32,
        debug_lines: &[(Vec3, Vec3, [f32; 4])],
        egui_primitives: &[egui::ClippedPrimitive],
        egui_textures_delta: &egui::TexturesDelta,
        screen_descriptor: &egui_wgpu::ScreenDescriptor,
    ) {
        let aspect = (self.config.width as f32) / (self.config.height.max(1) as f32);
        let proj = Mat4::perspective_rh(
            self.fov_deg.clamp(28.0, 95.0).to_radians(),
            aspect,
            0.25,
            45_000.0,
        );
        let view = Mat4::look_at_rh(camera_pos, camera_target, Vec3::Y);
        let view_proj = proj * view;

        let (sun_dir, sun_color, mut fog_color, clear_col) =
            compute_sky_lighting(time_of_day_hours);
        // Pack dynamic exponential fog density into fog_color.w (at 20km -> 0.000065)
        fog_color[3] = 1.3 / self.visibility_m.clamp(400.0, 45_000.0);
        self.frame_time_sec += 1.0 / 60.0;

        // Dynamic 4096x4096 directional sun shadow frustum:
        // - Inside 3D cockpit (<22m from CG): tight ±5.5m box around pilot camera (~2.7 mm/texel!)
        // - Close exterior (<65m): ±48m box around aircraft (~2.3 cm/texel)
        // - Far exterior: ±220m box for terminal & scenery shadows
        let cam_to_ac = (camera_pos - aircraft_pos).length();
        let (light_target, shadow_dist, half_ext, z_near, z_far) = if cam_to_ac < 22.0 {
            (camera_pos, 40.0, 5.5, 1.0, 95.0)
        } else if cam_to_ac < 65.0 {
            (aircraft_pos, 160.0, 48.0, 5.0, 360.0)
        } else {
            (
                Vec3::new(aircraft_pos.x, aircraft_pos.y.min(200.0), aircraft_pos.z),
                380.0,
                220.0,
                10.0,
                900.0,
            )
        };
        let light_pos = light_target + sun_dir * shadow_dist;
        let light_view = Mat4::look_at_rh(light_pos, light_target, Vec3::Y);
        let light_proj = Mat4::orthographic_rh(-half_ext, half_ext, -half_ext, half_ext, z_near, z_far);
        let light_view_proj = light_proj * light_view;

        // Cascade 1 (Far 2048x2048 ±320m around aircraft for simultaneous airport buildings & forest shadows)
        let far_target = Vec3::new(aircraft_pos.x, aircraft_pos.y.min(200.0), aircraft_pos.z);
        let far_pos = far_target + sun_dir * 480.0;
        let light_view_proj_far =
            Mat4::orthographic_rh(-320.0, 320.0, -320.0, 320.0, 10.0, 1100.0)
                * Mat4::look_at_rh(far_pos, far_target, Vec3::Y);

        let l_pos = aircraft_pos + aircraft_rot * Vec3::new(0.0, -0.4, -3.5);
        let l_dir = (aircraft_rot * Vec3::new(0.0, -0.18, -1.0)).normalize_or_zero();
        let l_intensity = if self.landing_light_on {
            (1.15 - sun_color[3]).clamp(0.15, 1.0)
        } else {
            0.0
        };

        // 4 Real-Time Dynamic Point Lights (Cockpit Dome/Glareshield, Port Red Nav, Starboard Green Nav, Beacon/Strobe)
        let night_factor = (1.15 - sun_color[3]).clamp(0.0, 1.0);
        let panel_brt = datarefs
            .get("sim/cockpit2/switches/panel_brightness_ratio[0]")
            .clamp(0.35, 1.0);
        let dome_pos = camera_pos + Vec3::new(0.0, 0.25, 0.0);
        let dome_int = if cam_to_ac < 22.0 {
            (0.10 + night_factor * 0.55) * panel_brt
        } else {
            0.0
        };
        let wing_half = if cam_to_ac < 22.0 { 5.5 } else { 15.0 };
        let port_nav_pos = aircraft_pos + aircraft_rot * Vec3::new(-wing_half, 0.2, 0.5);
        let stbd_nav_pos = aircraft_pos + aircraft_rot * Vec3::new(wing_half, 0.2, 0.5);
        let nav_on = datarefs.get("sim/cockpit2/switches/navigation_lights_on") >= 0.5
            || night_factor > 0.35;
        let nav_int = if nav_on {
            0.25 + night_factor * 1.45
        } else {
            0.0
        };
        let beacon_pos = aircraft_pos + aircraft_rot * Vec3::new(0.0, 2.2, 1.5);
        let beacon_pulse = ((self.frame_time_sec * 4.2).sin() * 0.5 + 0.5).powi(4);
        let beacon_on = datarefs.get("sim/cockpit2/switches/beacon_on") >= 0.5
            || night_factor > 0.35;
        let beacon_int = if beacon_on {
            (0.35 + night_factor * 1.65) * (0.25 + 0.75 * beacon_pulse)
        } else {
            0.0
        };
        let contact_radius = if self.aircraft.as_ref().map(|a| a.parts.len()).unwrap_or(0) > 14 {
            16.5
        } else {
            5.5
        };

        let cam_u = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            light_view_proj: light_view_proj.to_cols_array_2d(),
            light_view_proj_far: light_view_proj_far.to_cols_array_2d(),
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, self.frame_time_sec],
            camera_pos: [
                camera_pos.x,
                camera_pos.y,
                camera_pos.z,
                if self.shadows_enabled { 1.0 } else { 0.0 },
            ],
            sun_color,
            fog_color,
            landing_light_pos: [l_pos.x, l_pos.y, l_pos.z, l_intensity],
            landing_light_dir: [l_dir.x, l_dir.y, l_dir.z, 0.90],
            point_lights_pos: [
                [dome_pos.x, dome_pos.y, dome_pos.z, 2.8],
                [port_nav_pos.x, port_nav_pos.y, port_nav_pos.z, 26.0],
                [stbd_nav_pos.x, stbd_nav_pos.y, stbd_nav_pos.z, 26.0],
                [beacon_pos.x, beacon_pos.y, beacon_pos.z, 32.0],
            ],
            point_lights_col: [
                [1.0, 0.68, 0.36, dome_int],
                [1.0, 0.14, 0.10, nav_int],
                [0.12, 1.0, 0.32, nav_int],
                [1.0, 0.18, 0.10, beacon_int],
            ],
            aircraft_shadow_info: [
                aircraft_pos.x,
                aircraft_pos.y,
                aircraft_pos.z,
                contact_radius,
            ],
            weather_fx: [
                self.precipitation,
                self.lightning_flash,
                self.wiper_angle_rad,
                self.aurora_intensity,
            ],
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&cam_u));

        // Gather draw calls & write dynamic model transforms
        struct DrawItem {
            mesh_source: MeshSource,
            offset: u32,
            count: u32,
            slot: u32,
            transparent: bool,
            use_panel_tex: bool,
        }
        enum MeshSource {
            World(usize),
            Scenery(usize),
            Aircraft(usize),
        }

        let mut staging = vec![0u8; MAX_DRAWS_PER_FRAME * MODEL_ALIGN];
        let mut draw_items: Vec<DrawItem> = Vec::with_capacity(128);
        let mut next_slot: usize = 0;

        let mut push_matrix = |mat: Mat4| -> Option<u32> {
            if next_slot >= MAX_DRAWS_PER_FRAME {
                return None;
            }
            let slot = next_slot;
            next_slot += 1;
            let mu = ModelUniform {
                model: mat.to_cols_array_2d(),
            };
            let bytes = bytemuck::bytes_of(&mu);
            staging[slot * MODEL_ALIGN..slot * MODEL_ALIGN + bytes.len()].copy_from_slice(bytes);
            Some((slot * MODEL_ALIGN) as u32)
        };

        // World meshes
        if let Some(id_slot) = push_matrix(Mat4::IDENTITY) {
            for (idx, m) in self.world_meshes.iter().enumerate() {
                draw_items.push(DrawItem {
                    mesh_source: MeshSource::World(idx),
                    offset: 0,
                    count: m.num_indices,
                    slot: id_slot,
                    transparent: m.transparent,
                    use_panel_tex: false,
                });
            }
        }

        // 3D Scenery building & landmark instances from overlay DSFs
        for inst in &self.scenery_instances {
            if let Some(slot) = push_matrix(inst.transform) {
                let m = &self.scenery_meshes[inst.mesh_idx];
                draw_items.push(DrawItem {
                    mesh_source: MeshSource::Scenery(inst.mesh_idx),
                    offset: 0,
                    count: m.num_indices,
                    slot,
                    transparent: m.transparent,
                    use_panel_tex: false,
                });
            }
        }

        // Update dynamic 3D cockpit instrument panel gauges before drawing
        if let Some(acf_render) = self.aircraft.as_mut() {
            if let Some(panel) = acf_render.dynamic_panel.as_mut() {
                panel.update(&self.queue, datarefs);
            }
        }

        // Aircraft OBJ8 meshes with live animation evaluation & 1:1 INN/OUT cockpit visibility
        let is_external_view = datarefs.get("sim/graphics/view/view_is_external") > 0.5;
        let acf_world = Mat4::from_rotation_translation(aircraft_rot, aircraft_pos);
        if let Some(acf_render) = &self.aircraft {
            for (p_idx, part) in acf_render.parts.iter().enumerate() {
                if !part.visibility.is_visible(is_external_view) {
                    continue;
                }
                let part_base = acf_world * Mat4::from_translation(part.offset_rel_cg);
                let draws = part.model.evaluate_draws_full(|dr| datarefs.get(dr));
                for (anim_mat, offset, count, _manip, use_panel_tex) in draws {
                    if let Some(slot) = push_matrix(part_base * anim_mat) {
                        draw_items.push(DrawItem {
                            mesh_source: MeshSource::Aircraft(p_idx),
                            offset,
                            count,
                            slot,
                            transparent: part.mesh.transparent,
                            use_panel_tex,
                        });
                    }
                }
            }
        }

        if next_slot > 0 {
            self.queue.write_buffer(
                &self.model_buffer,
                0,
                &staging[..next_slot * MODEL_ALIGN],
            );
        }

        for (id, image_delta) in &egui_textures_delta.set {
            self.egui_renderer
                .update_texture(&self.device, &self.queue, *id, image_delta);
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame_encoder"),
            });

        self.egui_renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            egui_primitives,
            screen_descriptor,
        );

        // Pass 0: 2048x2048 Directional Sun Shadow Map (Aircraft + Opaque Scenery)
        if self.shadows_enabled {
            let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            spass.set_pipeline(&self.shadow_pipeline);
            spass.set_bind_group(0, &self.shadow_camera_bg, &[]);
            for item in draw_items.iter().filter(|d| !d.transparent) {
                let mesh = match item.mesh_source {
                    MeshSource::World(_) => continue, // ground/runways receive shadows
                    MeshSource::Scenery(i) => &self.scenery_meshes[i],
                    MeshSource::Aircraft(i) => &self.aircraft.as_ref().unwrap().parts[i].mesh,
                };
                spass.set_bind_group(1, &self.model_bind_group, &[item.slot]);
                spass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                spass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                spass.draw_indexed(item.offset..item.offset + item.count, 0, 0..1);
            }
            drop(spass);
            // Pass 0b: Cascade 1 Far Shadow Map (2048x2048 ±320m for buildings, trees & airport scenery)
            let mut spass_far = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow_pass_far"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_far_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            spass_far.set_pipeline(&self.shadow_far_pipeline);
            spass_far.set_bind_group(0, &self.shadow_camera_bg, &[]);
            for item in draw_items.iter().filter(|d| !d.transparent) {
                let mesh = match item.mesh_source {
                    MeshSource::World(_) => continue,
                    MeshSource::Scenery(i) => &self.scenery_meshes[i],
                    MeshSource::Aircraft(i) => &self.aircraft.as_ref().unwrap().parts[i].mesh,
                };
                spass_far.set_bind_group(1, &self.model_bind_group, &[item.slot]);
                spass_far.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                spass_far.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                spass_far.draw_indexed(item.offset..item.offset + item.count, 0, 0..1);
            }
        }

        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.msaa_view,
                    resolve_target: Some(output_view),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_col),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                occlusion_query_set: None,
                timestamp_writes: None,
            });

            // Pass 0.5: Procedural Rayleigh Sky Dome, Sun Disc & Night Starfield
            rpass.set_pipeline(&self.sky_pipeline);
            rpass.set_bind_group(0, &self.camera_bind_group, &[]);
            rpass.draw(0..3, 0..1);

            // Pass 1: Opaque geometry
            rpass.set_pipeline(&self.opaque_pipeline);
            rpass.set_bind_group(0, &self.camera_bind_group, &[]);
            for item in draw_items.iter().filter(|d| !d.transparent) {
                let mesh = match item.mesh_source {
                    MeshSource::World(i) => &self.world_meshes[i],
                    MeshSource::Scenery(i) => &self.scenery_meshes[i],
                    MeshSource::Aircraft(i) => &self.aircraft.as_ref().unwrap().parts[i].mesh,
                };
                let tex_bg = if item.use_panel_tex {
                    self.aircraft
                        .as_ref()
                        .and_then(|a| a.dynamic_panel.as_ref().map(|p| p.bind_group.as_ref()))
                        .unwrap_or(&mesh.texture_bind_group)
                } else {
                    &mesh.texture_bind_group
                };
                rpass.set_bind_group(1, &self.model_bind_group, &[item.slot]);
                rpass.set_bind_group(2, tex_bg, &[]);
                rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                rpass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(item.offset..item.offset + item.count, 0, 0..1);
            }

            // Pass 2: Transparent geometry (glass, prop disc)
            rpass.set_pipeline(&self.alpha_pipeline);
            rpass.set_bind_group(0, &self.camera_bind_group, &[]);
            for item in draw_items.iter().filter(|d| d.transparent) {
                let mesh = match item.mesh_source {
                    MeshSource::World(i) => &self.world_meshes[i],
                    MeshSource::Scenery(i) => &self.scenery_meshes[i],
                    MeshSource::Aircraft(i) => &self.aircraft.as_ref().unwrap().parts[i].mesh,
                };
                let tex_bg = if item.use_panel_tex {
                    self.aircraft
                        .as_ref()
                        .and_then(|a| a.dynamic_panel.as_ref().map(|p| p.bind_group.as_ref()))
                        .unwrap_or(&mesh.texture_bind_group)
                } else {
                    &mesh.texture_bind_group
                };
                rpass.set_bind_group(1, &self.model_bind_group, &[item.slot]);
                rpass.set_bind_group(2, tex_bg, &[]);
                rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                rpass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                rpass.draw_indexed(item.offset..item.offset + item.count, 0, 0..1);
            }

            // Pass 2b: Convert orthogonal 3-axis light stars AND native OBJ8 LIGHT_NAMED/LIGHT_CUSTOM
            // into camera-facing HDR Additive Billboard Halos, and render remaining lines via LineList.
            {
                let cam_fwd = (camera_target - camera_pos).normalize_or_zero();
                let cam_right = cam_fwd.cross(Vec3::Y).normalize_or_zero();
                let cam_up = cam_right.cross(cam_fwd).normalize_or_zero();

                let mut line_verts: Vec<Vertex> = Vec::with_capacity(debug_lines.len() * 2);
                let mut glow_verts: Vec<Vertex> = Vec::new();
                let push_glow_quad = |glow_verts: &mut Vec<Vertex>, center: Vec3, base_r: f32, col: [f32; 4]| {
                    let dist = (center - camera_pos).length().max(2.0);
                    let r = (base_r * 1.9).max(dist * 0.0042).min(dist * 0.022);
                    let p_bl = center - cam_right * r - cam_up * r;
                    let p_br = center + cam_right * r - cam_up * r;
                    let p_tr = center + cam_right * r + cam_up * r;
                    let p_tl = center - cam_right * r + cam_up * r;
                    let mk = |p: Vec3, uv: [f32; 2]| Vertex {
                        position: p.to_array(),
                        normal: [0.0, 1.0, 0.0],
                        uv,
                        color: col,
                    };
                    glow_verts.extend_from_slice(&[
                        mk(p_bl, [-1.0, -1.0]),
                        mk(p_br, [1.0, -1.0]),
                        mk(p_tr, [1.0, 1.0]),
                        mk(p_bl, [-1.0, -1.0]),
                        mk(p_tr, [1.0, 1.0]),
                        mk(p_tl, [-1.0, 1.0]),
                    ]);
                };

                // Rotating civil airport green/white HDR beacon on top of each apt.dat beacon tower
                if night_factor > 0.15 {
                    let b_phase = (self.frame_time_sec * 1.4).sin();
                    let b_col = if b_phase >= 0.0 {
                        [0.12, 1.0, 0.35, 1.0]
                    } else {
                        [1.0, 0.98, 0.90, 1.0]
                    };
                    for &b_pos in &self.airport_beacons {
                        push_glow_quad(&mut glow_verts, b_pos, 1.15, b_col);
                    }
                }

                // Native OBJ8 LIGHT_NAMED / LIGHT_CUSTOM from all loaded aircraft parts (exact authored 3D coords!)
                if cam_to_ac > 3.5 {
                    if let Some(acf_render) = &self.aircraft {
                        for part in &acf_render.parts {
                            let part_base = acf_world * Mat4::from_translation(part.offset_rel_cg);
                            for (l_pos_local, l_rad, l_col) in
                                part.model.evaluate_lights(|dr| datarefs.get(dr), self.frame_time_sec)
                            {
                                let world_l = part_base.transform_point3(l_pos_local);
                                push_glow_quad(&mut glow_verts, world_l, l_rad, l_col);
                            }
                        }
                    }
                }

                let mut idx = 0usize;
                while idx < debug_lines.len() {
                    let is_star = if idx + 2 < debug_lines.len() {
                        let (a0, b0, c0) = debug_lines[idx];
                        let (a1, b1, c1) = debug_lines[idx + 1];
                        let (a2, b2, c2) = debug_lines[idx + 2];
                        let m0 = (a0 + b0) * 0.5;
                        let m1 = (a1 + b1) * 0.5;
                        let m2 = (a2 + b2) * 0.5;
                        let same_mid = m0.distance_squared(m1) < 1e-4 && m0.distance_squared(m2) < 1e-4;
                        let same_col = c0 == c1 && c0 == c2;
                        let d0 = (b0 - a0).abs();
                        let d1 = (b1 - a1).abs();
                        let d2 = (b2 - a2).abs();
                        let ortho = d0.x > 0.01 && d0.y < 1e-3 && d1.y > 0.01 && d2.z > 0.01;
                        same_mid && same_col && ortho
                    } else {
                        false
                    };

                    if is_star {
                        let (a0, b0, col) = debug_lines[idx];
                        let center = (a0 + b0) * 0.5;
                        let base_r = (b0 - a0).length() * 0.5;
                        push_glow_quad(&mut glow_verts, center, base_r, col);
                        idx += 3;
                    } else {
                        let (a, b, col) = debug_lines[idx];
                        line_verts.push(Vertex {
                            position: a.to_array(),
                            normal: [0.0, 1.0, 0.0],
                            uv: [0.0, 0.0],
                            color: col,
                        });
                        line_verts.push(Vertex {
                            position: b.to_array(),
                            normal: [0.0, 1.0, 0.0],
                            uv: [0.0, 0.0],
                            color: col,
                        });
                        idx += 1;
                    }
                }
                // 3D Particles (touchdown tire smoke, FL280 contrails, wingtip condensation vortices)
                for p in &self.particles.items {
                    let fade = (1.0 - (p.age / p.max_age.max(0.01))).clamp(0.0, 1.0);
                    let col = [
                        p.color[0] * fade,
                        p.color[1] * fade,
                        p.color[2] * fade,
                        p.color[3] * fade,
                    ];
                    push_glow_quad(&mut glow_verts, p.pos, p.size_m, col);
                }
                // 3D Traffic HDR nav & beacon lights
                for &(pos, rad, col) in &self.traffic_lights {
                    push_glow_quad(&mut glow_verts, pos, rad, col);
                }
                // Draw glowing green 3D ATC taxi-route guidance ribbon, dynamic windsocks & 3D traffic aircraft
                for opt_mesh in [
                    &self.active_taxi_route_mesh,
                    &self.windsock_mesh,
                    &self.traffic_mesh,
                    &self.ground_services_mesh,
                    &self.ambient_actors_mesh,
                ] {
                    if let Some(m) = opt_mesh.as_ref() {
                        rpass.set_pipeline(&self.opaque_pipeline);
                        rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                        rpass.set_bind_group(1, &self.model_bind_group, &[0]);
                        rpass.set_bind_group(2, &m.texture_bind_group, &[]);
                        rpass.set_vertex_buffer(0, m.vertex_buffer.slice(..));
                        rpass.set_index_buffer(m.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..m.num_indices, 0, 0..1);
                    }
                }
                if !line_verts.is_empty() {
                    let line_vb = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("debug_lines_vb"),
                            contents: bytemuck::cast_slice(&line_verts),
                            usage: wgpu::BufferUsages::VERTEX,
                        });
                    rpass.set_pipeline(&self.line_pipeline);
                    rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                    rpass.set_bind_group(1, &self.model_bind_group, &[0]);
                    rpass.set_bind_group(2, &self.white_texture_bg, &[]);
                    rpass.set_vertex_buffer(0, line_vb.slice(..));
                    rpass.draw(0..line_verts.len() as u32, 0..1);
                }
                if !glow_verts.is_empty() {
                    let glow_vb = self
                        .device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("light_glow_vb"),
                            contents: bytemuck::cast_slice(&glow_verts),
                            usage: wgpu::BufferUsages::VERTEX,
                        });
                    rpass.set_pipeline(&self.glow_pipeline);
                    rpass.set_bind_group(0, &self.camera_bind_group, &[]);
                    rpass.set_bind_group(1, &self.model_bind_group, &[0]);
                    rpass.set_bind_group(2, &self.white_texture_bg, &[]);
                    rpass.set_vertex_buffer(0, glow_vb.slice(..));
                    rpass.draw(0..glow_verts.len() as u32, 0..1);
                }
            }
        }

        // Pass 3: egui HUD overlay (rendered onto non-sRGB view alias for zero double-gamma!)
        {
            let rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: egui_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            let mut rpass = rpass.forget_lifetime();
            self.egui_renderer
                .render(&mut rpass, egui_primitives, screen_descriptor);
        }

        self.queue.submit(std::iter::once(encoder.finish()));

        for id in &egui_textures_delta.free {
            self.egui_renderer.free_texture(id);
        }
    }

    /// Render the 3D scene offscreen and return raw tightly-packed RGBA8 pixels.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_rgba(
        &mut self,
        camera_pos: Vec3,
        camera_target: Vec3,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
        time_of_day_hours: f32,
        debug_lines: &[(Vec3, Vec3, [f32; 4])],
    ) -> Result<Vec<u8>, String> {
        let empty_delta = egui::TexturesDelta::default();
        self.render_to_rgba_with_ui(
            camera_pos,
            camera_target,
            aircraft_pos,
            aircraft_rot,
            datarefs,
            time_of_day_hours,
            debug_lines,
            &[],
            &empty_delta,
        )
    }

    /// Render the 3D scene + live `egui` UI overlay offscreen into an RGBA8 buffer on Metal/Vulkan/DX12.
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_rgba_with_ui(
        &mut self,
        camera_pos: Vec3,
        camera_target: Vec3,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
        time_of_day_hours: f32,
        debug_lines: &[(Vec3, Vec3, [f32; 4])],
        egui_paint_jobs: &[egui::ClippedPrimitive],
        egui_textures_delta: &egui::TexturesDelta,
    ) -> Result<Vec<u8>, String> {
        let width = self.config.width;
        let height = self.config.height;

        let ui_format = non_srgb_ui_format(self.config.format);
        let color_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen_color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[ui_format],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let egui_view = color_tex.create_view(&wgpu::TextureViewDescriptor {
            format: Some(ui_format),
            ..Default::default()
        });

        let screen_desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: 1.0,
        };
        self.render_frame(
            &color_view,
            &egui_view,
            camera_pos,
            camera_target,
            aircraft_pos,
            aircraft_rot,
            datarefs,
            time_of_day_hours,
            debug_lines,
            egui_paint_jobs,
            egui_textures_delta,
            &screen_desc,
        );

        let bytes_per_pixel = 4u32;
        let unpadded_bytes_per_row = width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buffer_size = (padded_bytes_per_row * height) as u64;

        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screenshot_readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("screenshot_copy"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &color_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| format!("{e:?}"))?;

        let data = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height as usize {
            let start = row * padded_bytes_per_row as usize;
            let end = start + unpadded_bytes_per_row as usize;
            rgba.extend_from_slice(&data[start..end]);
        }
        drop(data);
        readback.unmap();
        Ok(rgba)
    }

    /// Render the 3D scene offscreen and save directly to a PNG file.
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_png(
        &mut self,
        camera_pos: Vec3,
        camera_target: Vec3,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
        time_of_day_hours: f32,
        debug_lines: &[(Vec3, Vec3, [f32; 4])],
        output_path: &Path,
    ) -> Result<(), String> {
        let rgba = self.render_to_rgba(
            camera_pos,
            camera_target,
            aircraft_pos,
            aircraft_rot,
            datarefs,
            time_of_day_hours,
            debug_lines,
        )?;
        if let Some(parent) = output_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(
            output_path,
            &rgba,
            self.config.width,
            self.config.height,
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
    }

    /// Render the 3D scene + live `egui` UI overlay offscreen and save directly to a PNG file.
    #[allow(clippy::too_many_arguments)]
    pub fn render_to_png_with_ui(
        &mut self,
        camera_pos: Vec3,
        camera_target: Vec3,
        aircraft_pos: Vec3,
        aircraft_rot: Quat,
        datarefs: &DataRefStore,
        time_of_day_hours: f32,
        debug_lines: &[(Vec3, Vec3, [f32; 4])],
        egui_paint_jobs: &[egui::ClippedPrimitive],
        egui_textures_delta: &egui::TexturesDelta,
        output_path: &Path,
    ) -> Result<(), String> {
        let rgba = self.render_to_rgba_with_ui(
            camera_pos,
            camera_target,
            aircraft_pos,
            aircraft_rot,
            datarefs,
            time_of_day_hours,
            debug_lines,
            egui_paint_jobs,
            egui_textures_delta,
        )?;
        if let Some(parent) = output_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(
            output_path,
            &rgba,
            self.config.width,
            self.config.height,
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
    }
}

/// Load a PNG/image file as tightly-packed `(width, height, rgba8)` bytes (e.g. X-Plane `*_icon11.png` thumbnails).
pub fn load_png_rgba(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?.to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// Map an sRGB swapchain/offscreen format (`Rgba8UnormSrgb` / `Bgra8UnormSrgb`) to its non-sRGB alias for `egui`.
pub fn non_srgb_ui_format(fmt: wgpu::TextureFormat) -> wgpu::TextureFormat {
    fmt.remove_srgb_suffix()
}

/// Pure helper matching `shader.wgsl` sea-level Puget Sound water classification.
pub fn classify_water_vertex(color: [f32; 4], normal_y: f32) -> bool {
    color[2] > color[0] * 1.45 && color[2] > 0.30 && normal_y.abs() > 0.94
}

/// Encode a sequence of RGBA8 frames into a looping animated GIF file (downscaled to `out_w x out_h`).
pub fn save_animated_gif(
    frames_rgba: &[Vec<u8>],
    src_w: u32,
    src_h: u32,
    out_w: u32,
    out_h: u32,
    delay_ms: u32,
    output_path: &Path,
) -> Result<(), String> {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame, RgbaImage};

    if let Some(parent) = output_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = std::fs::File::create(output_path).map_err(|e| e.to_string())?;
    let mut encoder = GifEncoder::new_with_speed(file, 10);
    encoder
        .set_repeat(Repeat::Infinite)
        .map_err(|e| e.to_string())?;

    for raw in frames_rgba {
        let img = RgbaImage::from_raw(src_w, src_h, raw.clone())
            .ok_or_else(|| "invalid RGBA frame size".to_string())?;
        let resized = image::imageops::resize(
            &img,
            out_w,
            out_h,
            image::imageops::FilterType::Triangle,
        );
        let frame = Frame::from_parts(
            resized,
            0,
            0,
            Delay::from_numer_denom_ms(delay_ms, 1),
        );
        encoder.encode_frame(frame).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    transparent: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if transparent {
            "alpha_pipeline"
        } else {
            "opaque_pipeline"
        }),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[Vertex::layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(if transparent {
                    wgpu::BlendState::ALPHA_BLENDING
                } else {
                    wgpu::BlendState::REPLACE
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: !transparent,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: MSAA_SAMPLES,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview: None,
        cache: None,
    })
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth_texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: MSAA_SAMPLES,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_msaa_view(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("msaa_color_texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: MSAA_SAMPLES,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_rgba_texture_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        size,
    );
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_linear_rgba_texture_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * width),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[allow(clippy::too_many_arguments)]
fn create_rgba_texture_bg(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    lit_view: &wgpu::TextureView,
    normal_view: &wgpu::TextureView,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::BindGroup {
    let view = create_rgba_texture_view(device, queue, width, height, rgba, label);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(lit_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(normal_view),
            },
        ],
    })
}

/// Resolve an X-Plane texture path across priority directories (`livery/objects`, `livery`,
/// `objects`, `aircraft_dir`) with automatic `.dds` ↔ `.png` extension fallback.
fn find_texture_with_ext_fallback(dirs: &[std::path::PathBuf], tex_name: &str) -> Option<std::path::PathBuf> {
    let base_path = Path::new(tex_name);
    let stem_with_dir = base_path.with_extension("");
    let alt_dds = stem_with_dir.with_extension("dds");
    let alt_png = stem_with_dir.with_extension("png");
    for dir in dirs {
        let exact = dir.join(tex_name);
        if exact.is_file() {
            return Some(exact);
        }
        let dds = dir.join(&alt_dds);
        if dds.is_file() {
            return Some(dds);
        }
        let png = dir.join(&alt_png);
        if png.is_file() {
            return Some(png);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn load_image_texture_bg(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    default_lit_view: &wgpu::TextureView,
    default_normal_view: &wgpu::TextureView,
    path: &Path,
    lit_path: Option<&Path>,
    normal_path: Option<&Path>,
) -> Option<wgpu::BindGroup> {
    load_image_texture_bg_pbr(
        device,
        queue,
        layout,
        sampler,
        default_lit_view,
        default_normal_view,
        path,
        lit_path,
        normal_path,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn load_image_texture_bg_pbr(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    default_lit_view: &wgpu::TextureView,
    default_normal_view: &wgpu::TextureView,
    path: &Path,
    lit_path: Option<&Path>,
    normal_path: Option<&Path>,
    normal_metalness: bool,
) -> Option<wgpu::BindGroup> {
    let mut img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    // Soften overly opaque painted specular streaks on cockpit windshield glass textures
    let fname_lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fname_lower.contains("glass")
        || fname_lower.contains("windshield")
        || fname_lower.contains("tint")
        || fname_lower.contains("dirt")
        || fname_lower.contains("_hud")
    {
        let mult = if fname_lower.contains("_hud") || fname_lower.contains("tint") || fname_lower.contains("dirt") {
            10
        } else {
            28
        };
        for px in img.as_mut().chunks_exact_mut(4) {
            px[3] = ((px[3] as u32 * mult) / 100) as u8;
        }
    }
    let owned_lit = lit_path.and_then(|lp| {
        let li = image::open(lp).ok()?.to_rgba8();
        let (lw, lh) = li.dimensions();
        Some(create_rgba_texture_view(
            device,
            queue,
            lw,
            lh,
            li.as_raw(),
            lp.to_str().unwrap_or("obj8_lit"),
        ))
    });
    let owned_nml = normal_path.and_then(|np| {
        let mut ni = image::open(np).ok()?.to_rgba8();
        let (nw, nh) = ni.dimensions();
        // Non-NORMAL_METALNESS XP10 normal maps store Z=255 in the blue channel; zero it
        // so only true XP11 NORMAL_METALNESS assets receive metallic Fresnel reflections.
        if !normal_metalness {
            for px in ni.as_mut().chunks_exact_mut(4) {
                px[2] = 0;
            }
        }
        Some(create_linear_rgba_texture_view(
            device,
            queue,
            nw,
            nh,
            ni.as_raw(),
            np.to_str().unwrap_or("obj8_nml"),
        ))
    });
    let lit_ref = owned_lit.as_ref().unwrap_or(default_lit_view);
    let nml_ref = owned_nml.as_ref().unwrap_or(default_normal_view);
    Some(create_rgba_texture_bg(
        device,
        queue,
        layout,
        sampler,
        lit_ref,
        nml_ref,
        w,
        h,
        img.as_raw(),
        path.to_str().unwrap_or("obj8_tex"),
    ))
}

fn build_ground_mesh(half_size: f32, tile: f32) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    let steps = ((half_size * 2.0) / tile) as i32;
    let half_steps = steps / 2;

    for gx in -half_steps..half_steps {
        for gz in -half_steps..half_steps {
            let x0 = gx as f32 * tile;
            let z0 = gz as f32 * tile;
            let x1 = x0 + tile;
            let z1 = z0 + tile;
            let checker = (gx + gz) & 1 == 0;
            let col = if checker {
                [0.24, 0.42, 0.21, 1.0]
            } else {
                [0.21, 0.38, 0.19, 1.0]
            };
            push_quad(
                &mut verts,
                &mut idxs,
                Vec3::new(x0, -0.05, z0),
                Vec3::new(x1, -0.05, z0),
                Vec3::new(x1, -0.05, z1),
                Vec3::new(x0, -0.05, z1),
                col,
            );
        }
    }
    (verts, idxs)
}

#[allow(clippy::too_many_arguments)]
fn append_runway_geometry(
    surf_verts: &mut Vec<Vertex>,
    surf_idxs: &mut Vec<u32>,
    mark_verts: &mut Vec<Vertex>,
    mark_idxs: &mut Vec<u32>,
    end1: Vec3,
    end2: Vec3,
    width: f32,
    textured: bool,
) {
    let dir = Vec3::new(end2.x - end1.x, 0.0, end2.z - end1.z);
    let len = dir.length().max(50.0);
    let fwd = dir / len;
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let hw = width * 0.5;

    // Textured asphalt surface (tiled along runway length)
    let p0 = end1 - right * hw + Vec3::Y * 0.02;
    let p1 = end1 + right * hw + Vec3::Y * 0.02;
    let p2 = end2 + right * hw + Vec3::Y * 0.02;
    let p3 = end2 - right * hw + Vec3::Y * 0.02;
    let surf_col = if textured {
        [0.82, 0.83, 0.85, 1.0]
    } else {
        [0.16, 0.17, 0.19, 1.0]
    };
    let v_rep = (len / 45.0).max(1.0);
    let base = surf_verts.len() as u32;
    for (p, uv) in [
        (p0, [0.0, 0.0]),
        (p1, [1.0, 0.0]),
        (p2, [1.0, v_rep]),
        (p3, [0.0, v_rep]),
    ] {
        surf_verts.push(Vertex {
            position: p.to_array(),
            normal: [0.0, 1.0, 0.0],
            uv,
            color: surf_col,
        });
    }
    surf_idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);

    // Dashed white centerline (starts past the painted runway designator numbers)
    let dash_len = 30.0;
    let dash_gap = 25.0;
    let mut d = 75.0;
    while d + dash_len < len - 75.0 {
        let a = end1 + fwd * d + Vec3::Y * 0.04;
        let b = end1 + fwd * (d + dash_len) + Vec3::Y * 0.04;
        push_quad(
            mark_verts,
            mark_idxs,
            a - right * 0.45,
            a + right * 0.45,
            b + right * 0.45,
            b - right * 0.45,
            [0.92, 0.92, 0.90, 1.0],
        );
        d += dash_len + dash_gap;
    }

    // Threshold piano keys, side edge lines, 1000-ft Aiming Point blocks & Touchdown Zone bars
    let white = [0.94, 0.94, 0.92, 1.0];
    for side in [-1.0_f32, 1.0] {
        let edge_off = side * (hw - 0.85);
        let a = end1 + right * edge_off + Vec3::Y * 0.04;
        let b = end2 + right * edge_off + Vec3::Y * 0.04;
        push_quad(
            mark_verts,
            mark_idxs,
            a - right * 0.45,
            a + right * 0.45,
            b + right * 0.45,
            b - right * 0.45,
            white,
        );
    }
    for &start_dist in &[8.0_f32, len - 28.0] {
        for stripe in -3..=3 {
            let lat = stripe as f32 * (width * 0.11);
            let a = end1 + fwd * start_dist + right * lat + Vec3::Y * 0.04;
            let b = a + fwd * 20.0;
            push_quad(
                mark_verts,
                mark_idxs,
                a - right * 0.7,
                a + right * 0.7,
                b + right * 0.7,
                b - right * 0.7,
                white,
            );
        }
    }
    // 1000-ft Aiming Point Blocks (300m from each end) & Touchdown Zone Bars (150m & 450m)
    if len > 1100.0 {
        for &(from_end, bar_len, half_w_bar) in &[
            (150.0_f32, 22.0_f32, 1.4_f32),
            (300.0_f32, 46.0_f32, 3.2_f32),
            (450.0_f32, 22.0_f32, 1.4_f32),
        ] {
            for &dist in &[from_end, len - from_end - bar_len] {
                for side in [-1.0_f32, 1.0] {
                    let lat = side * (width * 0.24);
                    let a = end1 + fwd * dist + right * lat + Vec3::Y * 0.04;
                    let b = a + fwd * bar_len;
                    push_quad(
                        mark_verts,
                        mark_idxs,
                        a - right * half_w_bar,
                        a + right * half_w_bar,
                        b + right * half_w_bar,
                        b - right * half_w_bar,
                        white,
                    );
                }
            }
        }

        // 3D Runway Touchdown Zone Rubber Tire Skidmarks (dark charcoal streaks 115m..470m from both ends)
        let skid_dark = [0.07, 0.07, 0.08, 0.86];
        let skid_soft = [0.11, 0.11, 0.12, 0.62];
        for &start_dist in &[125.0_f32, len - 455.0] {
            let skid_len = 330.0_f32;
            for &(lat_frac, half_w, col) in &[
                (-0.11_f32, 1.85_f32, skid_dark),
                (0.11_f32, 1.85_f32, skid_dark),
                (-0.17_f32, 1.35_f32, skid_soft),
                (0.17_f32, 1.35_f32, skid_soft),
                (0.0_f32, 0.95_f32, skid_soft),
            ] {
                let lat = lat_frac * width;
                let a = end1 + fwd * start_dist + right * lat + Vec3::Y * 0.032;
                let b = a + fwd * skid_len;
                push_quad(
                    mark_verts,
                    mark_idxs,
                    a - right * half_w,
                    a + right * half_w,
                    b + right * half_w,
                    b - right * half_w,
                    col,
                );
            }
        }
    }
}

fn push_quad(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    color: [f32; 4],
) {
    let base = verts.len() as u32;
    for (p, uv) in [
        (p0, [0.0, 0.0]),
        (p1, [1.0, 0.0]),
        (p2, [1.0, 1.0]),
        (p3, [0.0, 1.0]),
    ] {
        verts.push(Vertex {
            position: p.to_array(),
            normal: [0.0, 1.0, 0.0],
            uv,
            color,
        });
    }
    idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn create_line_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("line_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[Vertex::layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_unlit",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: MSAA_SAMPLES,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview: None,
        cache: None,
    })
}

fn create_glow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("hdr_glow_pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vs_main",
            buffers: &[Vertex::layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fs_glow",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::SrcAlpha,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: MSAA_SAMPLES,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview: None,
        cache: None,
    })
}

fn compute_sky_lighting(hour: f32) -> (Vec3, [f32; 4], [f32; 4], wgpu::Color) {
    // 6:00 sunrise, 12:00 high sun, 18:00 sunset
    let angle = ((hour - 6.0) / 12.0 * std::f32::consts::PI).clamp(-0.2, std::f32::consts::PI + 0.2);
    let elev = angle.sin();
    let horiz = angle.cos();
    let sun_dir = Vec3::new(horiz * 0.85, elev.max(0.06), 0.42).normalize();

    let day = elev.clamp(0.0, 1.0);
    let sunset = (1.0 - (elev - 0.15).abs() * 3.5).clamp(0.0, 1.0);

    let sun_r = (0.98 * day + 0.95 * sunset).clamp(0.15, 1.0);
    let sun_g = (0.95 * day + 0.48 * sunset).clamp(0.12, 0.98);
    let sun_b = (0.88 * day + 0.18 * sunset).clamp(0.18, 0.92);
    let sun_color = [sun_r, sun_g, sun_b, (0.20 + day * 0.80).clamp(0.2, 1.0)];

    let sky_r = (0.06 + 0.38 * day + 0.35 * sunset).clamp(0.04, 0.85);
    let sky_g = (0.08 + 0.59 * day + 0.18 * sunset).clamp(0.05, 0.78);
    let sky_b = (0.16 + 0.74 * day - 0.05 * sunset).clamp(0.12, 0.94);

    let fog_color = [
        (sky_r + 0.14 * day).min(0.95),
        (sky_g + 0.08 * day).min(0.92),
        (sky_b + 0.04 * day).min(0.96),
        1.0,
    ];
    let clear_col = wgpu::Color {
        r: sky_r as f64,
        g: sky_g as f64,
        b: sky_b as f64,
        a: 1.0,
    };
    (sun_dir, sun_color, fog_color, clear_col)
}

fn build_dsf_terrain_mesh(
    scene: &RunwayScene,
    center_x: f32,
    center_z: f32,
    half_size: f32,
    divisions: usize,
    textured: bool,
) -> (Vec<Vertex>, Vec<u32>) {
    let n = divisions.max(16);
    let side = n + 1;
    let step = (half_size * 2.0) / (n as f32);

    let mut heights = vec![0.0_f32; side * side];
    let mut msls = vec![0.0_f32; side * side];

    for iz in 0..side {
        let z = center_z - half_size + iz as f32 * step;
        for ix in 0..side {
            let x = center_x - half_size + ix as f32 * step;
            let idx = iz * side + ix;
            let h = scene.sample_ground_y_local(x, z);
            heights[idx] = h - 0.06; // slightly below runway asphalt at y=0.02
            msls[idx] = scene.elevation_m + h;
        }
    }

    let mut verts = Vec::with_capacity(side * side);
    for iz in 0..side {
        let z = center_z - half_size + iz as f32 * step;
        for ix in 0..side {
            let x = center_x - half_size + ix as f32 * step;
            let idx = iz * side + ix;
            let h = heights[idx];
            let msl = msls[idx];

            let h_l = heights[iz * side + ix.saturating_sub(1)];
            let h_r = heights[iz * side + (ix + 1).min(n)];
            let h_d = heights[iz.saturating_sub(1) * side + ix];
            let h_u = heights[(iz + 1).min(n) * side + ix];
            let normal = Vec3::new(h_l - h_r, 2.0 * step, h_d - h_u).normalize_or_zero();

            let color = if textured {
                if msl <= 1.5 {
                    [0.14, 0.36, 0.62, 1.0] // Puget Sound coastal water
                } else if msl > 1050.0 {
                    [1.15, 1.18, 1.22, 1.0] // Alpine snow
                } else {
                    [0.72, 0.92, 0.64, 1.0] // Rich Pacific Northwest green tint over apt_tmp_wet.dds
                }
            } else {
                hypsometric_color(msl)
            };
            verts.push(Vertex {
                position: [x, h, z],
                normal: normal.to_array(),
                uv: [x / 210.0, z / 210.0],
                color,
            });
        }
    }

    let mut idxs = Vec::with_capacity(n * n * 6);
    for iz in 0..n {
        for ix in 0..n {
            let i00 = (iz * side + ix) as u32;
            let i10 = (iz * side + ix + 1) as u32;
            let i01 = ((iz + 1) * side + ix) as u32;
            let i11 = ((iz + 1) * side + ix + 1) as u32;
            idxs.extend_from_slice(&[i00, i10, i11, i00, i11, i01]);
        }
    }
    (verts, idxs)
}

fn hypsometric_color(elev_msl: f32) -> [f32; 4] {
    if elev_msl <= 1.5 {
        // Puget Sound / ocean / lake water
        [0.11, 0.27, 0.44, 1.0]
    } else if elev_msl < 110.0 {
        let t = (elev_msl - 1.5) / 108.5;
        [0.24 - 0.05 * t, 0.42 - 0.07 * t, 0.22 - 0.04 * t, 1.0]
    } else if elev_msl < 450.0 {
        let t = (elev_msl - 110.0) / 340.0;
        [0.19 - 0.03 * t, 0.35 - 0.07 * t, 0.18 - 0.02 * t, 1.0]
    } else if elev_msl < 1100.0 {
        let t = (elev_msl - 450.0) / 650.0;
        [0.16 + 0.24 * t, 0.28 + 0.09 * t, 0.16 + 0.18 * t, 1.0]
    } else {
        [0.86, 0.89, 0.93, 1.0]
    }
}

fn append_taxiway_polygon(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    points: &[Vec3],
    surface_code: i32,
    y_offset: f32,
) {
    if points.len() < 3 || points.len() > 200 {
        return;
    }
    // Skip grass/dirt overlays so they don't hide concrete aprons
    if surface_code == 3 || surface_code == 4 || surface_code == 15 {
        return;
    }
    let col = if surface_code == 2 {
        [0.88, 0.89, 0.90, 1.0] // concrete
    } else {
        [0.72, 0.74, 0.76, 1.0] // asphalt taxiway
    };
    let base = verts.len() as u32;
    for p in points {
        verts.push(Vertex {
            position: [p.x, y_offset, p.z],
            normal: [0.0, 1.0, 0.0],
            uv: [p.x / 35.0, p.z / 35.0],
            color: col,
        });
    }
    // Fan triangulation from vertex 0
    for i in 1..(points.len() as u32 - 1) {
        idxs.extend_from_slice(&[base, base + i, base + i + 1]);
    }
}

fn ray_triangle_intersect(orig: Vec3, dir: Vec3, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let eps = 1e-6;
    let e1 = v1 - v0;
    let e2 = v2 - v0;
    let h = dir.cross(e2);
    let a = e1.dot(h);
    if a.abs() < eps {
        return None;
    }
    let f = 1.0 / a;
    let s = orig - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = f * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = f * e2.dot(q);
    if t > eps {
        Some(t)
    } else {
        None
    }
}

/// Append 3D runway edge lights, threshold lights, centerline lights, approach lights,
/// and live 4-light PAPI glide-slope indicators (3° nominal) to the `LineList` buffer.
pub fn append_runway_lighting_lines(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    scene: &RunwayScene,
    aircraft_pos: Vec3,
    time_of_day_hours: f32,
) {
    let is_dusk_or_night = !(7.0..=18.0).contains(&time_of_day_hours);
    let star_r = if is_dusk_or_night { 1.35 } else { 0.85 };

    let add_light = |lines: &mut Vec<(Vec3, Vec3, [f32; 4])>, p: Vec3, r: f32, c: [f32; 4]| {
        let d_ac = (p - aircraft_pos).length();
        let eff_r = r * (d_ac / 180.0).clamp(0.14, 1.0);
        lines.push((p - Vec3::X * eff_r, p + Vec3::X * eff_r, c));
        lines.push((p - Vec3::Y * eff_r, p + Vec3::Y * eff_r, c));
        lines.push((p - Vec3::Z * eff_r, p + Vec3::Z * eff_r, c));
        let d = eff_r * 0.72;
        lines.push((
            p + Vec3::new(-d, -d, 0.0),
            p + Vec3::new(d, d, 0.0),
            c,
        ));
        lines.push((
            p + Vec3::new(-d, d, 0.0),
            p + Vec3::new(d, -d, 0.0),
            c,
        ));
    };

    let white = [1.0, 0.97, 0.88, 1.0];
    let yellow = [1.0, 0.76, 0.14, 1.0];
    let green = [0.15, 1.0, 0.35, 1.0];
    let red = [1.0, 0.14, 0.14, 1.0];

    for rwy in &scene.runways {
        let delta = Vec3::new(rwy.end2.x - rwy.end1.x, 0.0, rwy.end2.z - rwy.end1.z);
        let len = delta.length().max(100.0);
        let fwd = delta / len;
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let hw = rwy.width_m * 0.5 + 1.5;

        // 1. Live 4-light PAPI on the left side, 300m past end1 threshold (always active)
        let papi_origin = rwy.end1 + fwd * 300.0 - right * (hw + 14.0) + Vec3::Y * 1.1;
        let to_ac = aircraft_pos - papi_origin;
        let horiz_dist = Vec3::new(to_ac.x, 0.0, to_ac.z).length().max(10.0);
        let gs_angle_deg = (to_ac.y.max(0.0) / horiz_dist).atan().to_degrees();
        // Standard FAA/ICAO 3.0° PAPI transition angles (innermost to outermost)
        let papi_thresholds = [3.50_f32, 3.17, 2.83, 2.50];
        let papi_r = if is_dusk_or_night { 2.2 } else { 1.4 };
        for (i, &thresh) in papi_thresholds.iter().enumerate() {
            let p = papi_origin - right * (i as f32 * 6.5);
            let col = if gs_angle_deg > thresh { white } else { red };
            add_light(lines, p, papi_r, col);
        }

        if !is_dusk_or_night {
            continue;
        }

        // 2. Runway Edge Lights (every 60m; yellow in final 600m)
        let mut d = 0.0_f32;
        while d <= len {
            let col = if d > len - 600.0 { yellow } else { white };
            let base = rwy.end1 + fwd * d + Vec3::Y * 0.65;
            add_light(lines, base - right * hw, star_r, col);
            add_light(lines, base + right * hw, star_r, col);
            // Centerline lights every 60m
            if d > 30.0 && d < len - 30.0 {
                let cl_col = if d > len - 300.0 { red } else { white };
                add_light(lines, base - Vec3::Y * 0.35, star_r * 0.65, cl_col);
            }
            d += 60.0;
        }

        // 3. Threshold green lights (end1) and runway-end red lights (end2)
        for i in -4..=4 {
            let lat = (i as f32 / 4.0) * (rwy.width_m * 0.48);
            let p1 = rwy.end1 + right * lat + Vec3::Y * 0.7;
            let p2 = rwy.end2 + right * lat + Vec3::Y * 0.7;
            add_light(lines, p1, star_r * 1.15, green);
            add_light(lines, p2, star_r * 1.15, red);
        }

        // 4. Approach Lighting System (centerline bars extending 450m before end1)
        for step in 1..=9 {
            let dist = step as f32 * 50.0;
            let bar_center = rwy.end1 - fwd * dist + Vec3::Y * 1.2;
            let half_bar = if step == 6 { 18.0 } else { 4.5 };
            for &lat in &[-half_bar, 0.0, half_bar] {
                add_light(lines, bar_center + right * lat, star_r * 1.25, white);
            }
            if step <= 3 {
                // Red terminating sidebars near threshold
                add_light(lines, bar_center - right * 11.0, star_r * 1.1, red);
                add_light(lines, bar_center + right * 11.0, star_r * 1.1, red);
            }
        }
    }

    // 5. Blue Taxiway Edge Lights at dusk / night (apt.dat 110 taxiway perimeters)
    if is_dusk_or_night {
        let blue = [0.18, 0.52, 1.0, 1.0];
        let mut blue_count = 0usize;
        'tw_outer: for tw in &scene.taxiways {
            if tw.points.len() < 3 {
                continue;
            }
            let mut last_pt = tw.points[0];
            for &pt in &tw.points {
                if (pt - last_pt).length() >= 38.0 {
                    add_light(lines, pt + Vec3::Y * 0.55, star_r * 0.72, blue);
                    last_pt = pt;
                    blue_count += 1;
                    if blue_count >= 260 {
                        break 'tw_outer;
                    }
                }
            }
        }
    }
}

/// 1:1 X-Plane `ALSF-2` / `MALSR` Approach Lighting System with 720m centerline light bars,
/// 300m Decision Bar, red side-row bars, green threshold bar, and animated sequenced flashing
/// ("running rabbit") strobes racing toward the runway threshold (`time_sec`).
pub fn append_alsf2_approach_lights(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    scene: &RunwayScene,
    aircraft_pos: Vec3,
    time_of_day_hours: f32,
    time_sec: f32,
) {
    let is_dusk_or_night = !(7.5..=17.5).contains(&time_of_day_hours);
    if !is_dusk_or_night {
        return;
    }
    let add_star = |lines: &mut Vec<(Vec3, Vec3, [f32; 4])>, p: Vec3, r: f32, c: [f32; 4]| {
        let d_ac = (p - aircraft_pos).length();
        let eff_r = r * (d_ac / 220.0).clamp(0.28, 1.85);
        lines.push((p - Vec3::X * eff_r, p + Vec3::X * eff_r, c));
        lines.push((p - Vec3::Y * eff_r, p + Vec3::Y * eff_r, c));
        lines.push((p - Vec3::Z * eff_r, p + Vec3::Z * eff_r, c));
    };

    let white = [1.0, 0.98, 0.90, 1.0];
    let strobe = [0.92, 0.97, 1.0, 1.0];
    let red = [1.0, 0.14, 0.12, 1.0];
    let green = [0.12, 1.0, 0.36, 1.0];

    // Sequenced flashing "running rabbit" index (cycles 2x per second from station 24 -> 1)
    let rabbit_phase = ((time_sec * 2.0).fract() * 24.0) as i32;
    let rabbit_station = 24 - rabbit_phase; // 24 (720m out) racing inward to 1 (30m)

    for rwy in scene.runways.iter().take(2) {
        let delta = Vec3::new(rwy.end2.x - rwy.end1.x, 0.0, rwy.end2.z - rwy.end1.z);
        let len = delta.length().max(100.0);
        let fwd = delta / len;
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let hw = rwy.width_m * 0.5;

        // Green threshold bar across end1
        for k in -5..=5 {
            let p = rwy.end1 + right * (k as f32 * (hw / 5.0)) + Vec3::Y * 0.7;
            add_star(lines, p, 1.35, green);
        }

        // 24 ALSF-2 centerline stations extending 720m before end1 threshold (every 30m)
        for st in 1..=24 {
            let dist_before = st as f32 * 30.0;
            let base = rwy.end1 - fwd * dist_before + Vec3::Y * 0.9;

            // 5-light white centerline barlet
            for k in -2..=2 {
                add_star(lines, base + right * (k as f32 * 1.4), 1.15, white);
            }

            // Red side-row bars in final 300m (stations 1..=10)
            if st <= 10 {
                for side in [-1.0_f32, 1.0] {
                    for k in 0..3 {
                        let p = base + right * (side * (12.0 + k as f32 * 1.6));
                        add_star(lines, p, 1.25, red);
                    }
                }
            }

            // 300m Decision Crossbar (station 10: wide white bar)
            if st == 10 {
                for k in -8..=8 {
                    add_star(lines, base + right * (k as f32 * 2.2), 1.3, white);
                }
            }

            // Animated "Running Rabbit" sequenced high-intensity white flasher
            if (st - rabbit_station).abs() <= 1 {
                let r = if st == rabbit_station { 3.4 } else { 2.0 };
                add_star(lines, base + Vec3::Y * 0.4, r, strobe);
            }
        }
    }
}

/// Build a 3D Offshore Oil Rig (steel jacket legs, deck, derrick tower, flare boom & yellow/green `H` helipad).
fn append_oil_rig_mesh(verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, center: Vec3) {
    let mut add_box = |c: Vec3, half: Vec3, col: [f32; 4]| {
        let corners = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let faces: [([usize; 4], Vec3); 6] = [
            ([0, 1, 2, 3], Vec3::NEG_Z),
            ([5, 4, 7, 6], Vec3::Z),
            ([4, 0, 3, 7], Vec3::NEG_X),
            ([1, 5, 6, 2], Vec3::X),
            ([3, 2, 6, 7], Vec3::Y),
            ([4, 5, 1, 0], Vec3::NEG_Y),
        ];
        for (idx4, n) in faces {
            let vbase = verts.len() as u32;
            for &ci in &idx4 {
                verts.push(Vertex {
                    position: (c + corners[ci]).to_array(),
                    normal: n.to_array(),
                    uv: [0.5, 0.5],
                    color: col,
                });
            }
            idxs.extend_from_slice(&[vbase, vbase + 1, vbase + 2, vbase, vbase + 2, vbase + 3]);
        }
    };

    let rust_steel = [0.68, 0.28, 0.16, 1.0];
    let deck_grey = [0.34, 0.37, 0.40, 1.0];
    let helipad_green = [0.18, 0.46, 0.28, 1.0];
    let yellow = [0.96, 0.82, 0.14, 1.0];

    // 4 deep jacket legs into Puget Sound
    for &(lx, lz) in &[(-14.0, -14.0), (14.0, -14.0), (-14.0, 14.0), (14.0, 14.0)] {
        add_box(center + Vec3::new(lx, -78.0, lz), Vec3::new(2.2, 80.0, 2.2), rust_steel);
    }
    // Main platform deck + living quarters
    add_box(center, Vec3::new(19.0, 2.5, 19.0), deck_grey);
    add_box(center + Vec3::new(-9.0, 7.0, 6.0), Vec3::new(7.5, 4.5, 8.5), [0.88, 0.89, 0.90, 1.0]);
    // Tall drilling derrick tower
    add_box(center + Vec3::new(0.0, 22.0, -4.0), Vec3::new(3.2, 20.0, 3.2), rust_steel);
    // Cantilevered flare boom extending to port (-X)
    add_box(center + Vec3::new(-28.0, 14.0, -12.0), Vec3::new(14.0, 0.9, 0.9), [0.42, 0.44, 0.46, 1.0]);
    // Starboard cantilevered Helipad Deck (+X = +22.0) with bold yellow 'H'
    let heli_c = center + Vec3::new(22.0, 1.0, 0.0);
    add_box(heli_c, Vec3::new(11.5, 0.45, 11.5), helipad_green);
    add_box(heli_c + Vec3::new(-3.2, 0.52, 0.0), Vec3::new(0.85, 0.08, 4.8), yellow);
    add_box(heli_c + Vec3::new(3.2, 0.52, 0.0), Vec3::new(0.85, 0.08, 4.8), yellow);
    add_box(heli_c + Vec3::new(0.0, 0.52, 0.0), Vec3::new(3.2, 0.08, 0.85), yellow);
}

/// Draw glowing green perimeter lights on the Offshore Oil Rig helipad + red derrick beacon.
pub fn append_oil_rig_lights(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    time_of_day_hours: f32,
) {
    let green = [0.14, 1.0, 0.36, 1.0];
    let red = [1.0, 0.14, 0.12, 1.0];
    let heli_c = OIL_RIG_POS + Vec3::new(22.0, 1.8, 0.0);
    let r = if !(7.5..=17.5).contains(&time_of_day_hours) { 1.15 } else { 0.65 };
    for k in -2..=2 {
        let off = k as f32 * 5.0;
        for p in [
            heli_c + Vec3::new(off, 0.0, -11.0),
            heli_c + Vec3::new(off, 0.0, 11.0),
            heli_c + Vec3::new(-11.0, 0.0, off),
            heli_c + Vec3::new(11.0, 0.0, off),
        ] {
            lines.push((p - Vec3::X * r, p + Vec3::X * r, green));
            lines.push((p - Vec3::Y * r, p + Vec3::Y * r, green));
        }
    }
    let top = OIL_RIG_POS + Vec3::new(0.0, 43.0, -4.0);
    lines.push((top - Vec3::X * 1.8, top + Vec3::X * 1.8, red));
    lines.push((top - Vec3::Y * 1.8, top + Vec3::Y * 1.8, red));
}

/// Draw a flexible 3D aerial-refueling hose + red/white drogue basket trailing behind a tanker.
pub fn append_aerial_refueling_hose(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    tanker_pos: Vec3,
    tanker_rot: Quat,
) {
    let fwd = (tanker_rot * Vec3::NEG_Z).normalize_or_zero();
    let right = (tanker_rot * Vec3::X).normalize_or_zero();
    let up = (tanker_rot * Vec3::Y).normalize_or_zero();
    let start = tanker_pos - fwd * 10.0 - up * 1.2;
    let end = tanker_pos - fwd * 26.0 - up * 5.8;
    let hose_col = [0.22, 0.24, 0.26, 1.0];
    let orange = [1.0, 0.42, 0.08, 1.0];
    let white = [0.96, 0.97, 0.99, 1.0];

    let segs = 12usize;
    let mut prev = start;
    for i in 1..=segs {
        let t = i as f32 / segs as f32;
        let sag = 4.0 * t * (1.0 - t) * 1.4;
        let cur = start.lerp(end, t) - up * sag;
        lines.push((prev, cur, hose_col));
        prev = cur;
    }
    // Conical drogue basket ribs at `end`
    let r = 0.85_f32;
    for k in 0..8 {
        let a0 = (k as f32) * std::f32::consts::TAU / 8.0;
        let a1 = ((k + 1) as f32) * std::f32::consts::TAU / 8.0;
        let rim0 = end - fwd * 1.4 + (right * a0.cos() + up * a0.sin()) * r;
        let rim1 = end - fwd * 1.4 + (right * a1.cos() + up * a1.sin()) * r;
        let col = if k % 2 == 0 { orange } else { white };
        lines.push((end, rim0, col));
        lines.push((rim0, rim1, col));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmbientWorldActorKind {
    HotAirBalloon,
    FerryShip,
    BirdFlock,
    ShuttleOrbiter,
    MachVaporCone,
    SlingLoadCargo,
}

#[derive(Debug, Clone, Copy)]
pub struct AmbientWorldActor {
    pub kind: AmbientWorldActorKind,
    pub position: Vec3,
    pub yaw_rad: f32,
    pub primary_color: [f32; 4],
}

fn build_ambient_actors_geometry(actors: &[AmbientWorldActor]) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();

    let mut add_box = |center: Vec3, rot: Quat, half: Vec3, col: [f32; 4]| {
        let corners = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let faces: [([usize; 4], Vec3); 6] = [
            ([0, 1, 2, 3], Vec3::NEG_Z),
            ([5, 4, 7, 6], Vec3::Z),
            ([4, 0, 3, 7], Vec3::NEG_X),
            ([1, 5, 6, 2], Vec3::X),
            ([3, 2, 6, 7], Vec3::Y),
            ([4, 5, 1, 0], Vec3::NEG_Y),
        ];
        for (idx4, n_loc) in faces {
            let nw = (rot * n_loc).normalize_or_zero();
            let vbase = verts.len() as u32;
            for &ci in &idx4 {
                verts.push(Vertex {
                    position: (center + rot * corners[ci]).to_array(),
                    normal: nw.to_array(),
                    uv: [0.5, 0.5],
                    color: col,
                });
            }
            idxs.extend_from_slice(&[vbase, vbase + 1, vbase + 2, vbase, vbase + 2, vbase + 3]);
        }
    };

    for a in actors {
        let rot = Quat::from_rotation_y(a.yaw_rad);
        match a.kind {
            AmbientWorldActorKind::HotAirBalloon => {
                // Multi-tiered colorful hot-air balloon envelope + wicker basket + burner flame
                let alt_col = [0.98, 0.96, 0.92, 1.0];
                add_box(a.position + Vec3::Y * 14.0, rot, Vec3::new(7.5, 5.5, 7.5), a.primary_color);
                add_box(a.position + Vec3::Y * 20.5, rot, Vec3::new(5.6, 2.8, 5.6), alt_col);
                add_box(a.position + Vec3::Y * 8.0, rot, Vec3::new(5.2, 3.2, 5.2), alt_col);
                add_box(a.position + Vec3::Y * 4.5, rot, Vec3::new(2.8, 1.8, 2.8), a.primary_color);
                add_box(a.position + Vec3::Y * 2.2, rot, Vec3::new(0.7, 0.9, 0.7), [1.0, 0.62, 0.12, 1.0]); // flame
                add_box(a.position, rot, Vec3::new(1.3, 1.1, 1.3), [0.55, 0.36, 0.18, 1.0]); // basket
            }
            AmbientWorldActorKind::FerryShip => {
                // Washington State Ferry on Puget Sound (green trim + white superstructure + twin pilot houses)
                add_box(a.position + Vec3::Y * 2.5, rot, Vec3::new(11.0, 3.0, 48.0), [0.94, 0.96, 0.98, 1.0]);
                add_box(a.position + Vec3::Y * 5.8, rot, Vec3::new(10.5, 0.9, 46.0), [0.10, 0.52, 0.28, 1.0]);
                add_box(a.position + Vec3::Y * 9.5, rot, Vec3::new(9.0, 3.2, 34.0), [0.96, 0.97, 0.99, 1.0]);
                add_box(a.position + Vec3::Y * 14.2, rot, Vec3::new(5.5, 2.0, 12.0), [0.96, 0.97, 0.99, 1.0]);
            }
            AmbientWorldActorKind::BirdFlock => {}
            AmbientWorldActorKind::ShuttleOrbiter => {
                // High-detail NASA Space Shuttle Orbiter for B747-100 SCA piggyback separation
                let white = [0.95, 0.96, 0.97, 1.0];
                let tps_black = [0.12, 0.13, 0.15, 1.0];
                // Main fuselage + black thermal protection belly
                add_box(a.position + rot * Vec3::new(0.0, 1.2, 0.0), rot, Vec3::new(2.7, 2.1, 14.5), white);
                add_box(a.position + rot * Vec3::new(0.0, -0.7, 0.0), rot, Vec3::new(2.75, 0.45, 14.2), tps_black);
                // Nose cone (black RCC cap)
                add_box(a.position + rot * Vec3::new(0.0, 0.7, -16.8), rot, Vec3::new(1.4, 1.2, 2.6), tps_black);
                // Double-delta wings (white top, black leading edge & TPS underside)
                add_box(a.position + rot * Vec3::new(0.0, -0.2, 4.5), rot, Vec3::new(11.8, 0.45, 5.2), white);
                add_box(a.position + rot * Vec3::new(0.0, -0.65, 4.5), rot, Vec3::new(11.6, 0.25, 5.0), tps_black);
                add_box(a.position + rot * Vec3::new(0.0, -0.2, -2.5), rot, Vec3::new(6.8, 0.40, 4.2), white);
                // Tall vertical tail stabilizer + twin OMS engine pods
                add_box(a.position + rot * Vec3::new(0.0, 5.8, 12.2), rot, Vec3::new(0.45, 4.6, 3.4), white);
                add_box(a.position + rot * Vec3::new(-2.4, 2.6, 13.5), rot, Vec3::new(1.1, 1.1, 2.4), white);
                add_box(a.position + rot * Vec3::new(2.4, 2.6, 13.5), rot, Vec3::new(1.1, 1.1, 2.4), white);
            }
            AmbientWorldActorKind::MachVaporCone => {}
            AmbientWorldActorKind::SlingLoadCargo => {
                // High-visibility orange/red external helicopter cargo crate with steel frame straps
                add_box(a.position, rot, Vec3::new(1.35, 1.15, 1.35), a.primary_color);
                add_box(a.position + Vec3::Y * 1.18, rot, Vec3::new(1.40, 0.10, 1.40), [0.18, 0.20, 0.22, 1.0]);
                add_box(a.position - Vec3::Y * 1.18, rot, Vec3::new(1.40, 0.10, 1.40), [0.18, 0.20, 0.22, 1.0]);
            }
        }
    }
    for a in actors {
        if a.kind == AmbientWorldActorKind::BirdFlock {
            append_bird_flock_mesh(&mut verts, &mut idxs, a.position, a.yaw_rad, 18);
        } else if a.kind == AmbientWorldActorKind::MachVaporCone {
            append_mach_vapor_cone_mesh(&mut verts, &mut idxs, a.position, a.yaw_rad);
        }
    }

    (verts, idxs)
}

/// Append a 3D Prandtl-Glauert transonic Mach vapor condensation cone around a supersonic fighter.
pub fn append_mach_vapor_cone_mesh(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    center: Vec3,
    yaw_rad: f32,
) {
    let rot = Quat::from_rotation_y(yaw_rad);
    let segs = 28usize;
    let tip = center + rot * Vec3::new(0.0, 0.0, -3.5);
    let base_z = 4.2f32;
    let radius = 7.4f32;
    let col_tip = [0.96, 0.98, 1.0, 0.85];
    let col_rim = [0.92, 0.96, 1.0, 0.42];
    let tip_idx = verts.len() as u32;
    verts.push(Vertex {
        position: tip.to_array(),
        normal: (rot * Vec3::NEG_Z).to_array(),
        uv: [0.5, 0.0],
        color: col_tip,
    });
    for s in 0..=segs {
        let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
        let local = Vec3::new(ang.cos() * radius, ang.sin() * radius, base_z);
        let wp = center + rot * local;
        let wn = (rot * Vec3::new(ang.cos(), ang.sin(), -0.35)).normalize_or_zero();
        verts.push(Vertex {
            position: wp.to_array(),
            normal: wn.to_array(),
            uv: [s as f32 / segs as f32, 1.0],
            color: col_rim,
        });
    }
    for s in 0..segs as u32 {
        let a = tip_idx + 1 + s;
        let b = tip_idx + 2 + s;
        idxs.extend_from_slice(&[tip_idx, a, b, tip_idx, b, a]);
    }
}

/// Append a 3D Perry-Class Frigate (FFG-7) sailing in Puget Sound with stern helideck & white `H`.
pub fn append_frigate_mesh(verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, center: Vec3) {
    let mut add_box = |p: Vec3, half: Vec3, col: [f32; 4]| {
        let corners = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let faces: [([usize; 4], Vec3); 6] = [
            ([0, 1, 2, 3], Vec3::NEG_Z),
            ([5, 4, 7, 6], Vec3::Z),
            ([4, 0, 3, 7], Vec3::NEG_X),
            ([1, 5, 6, 2], Vec3::X),
            ([3, 2, 6, 7], Vec3::Y),
            ([4, 5, 1, 0], Vec3::NEG_Y),
        ];
        for (f, n) in faces {
            let vbase = verts.len() as u32;
            for &ci in &f {
                verts.push(Vertex {
                    position: (p + corners[ci]).to_array(),
                    normal: n.to_array(),
                    uv: [0.0, 0.0],
                    color: col,
                });
            }
            idxs.extend_from_slice(&[vbase, vbase + 1, vbase + 2, vbase, vbase + 2, vbase + 3]);
        }
    };
    let hull_gray = [0.46, 0.50, 0.54, 1.0];
    let deck_dark = [0.22, 0.24, 0.27, 1.0];
    let super_gray = [0.56, 0.60, 0.64, 1.0];
    let white = [0.96, 0.97, 0.98, 1.0];
    let yellow = [0.96, 0.80, 0.14, 1.0];
    // Main hull extending down to Puget Sound waterline
    add_box(center + Vec3::new(0.0, -72.0, 0.0), Vec3::new(9.2, 72.5, 58.0), hull_gray);
    // Pointed bow section
    add_box(center + Vec3::new(0.0, -68.0, -64.0), Vec3::new(5.5, 69.0, 10.0), hull_gray);
    // Forward bridge superstructure + radar mast + funnel
    add_box(center + Vec3::new(0.0, 7.5, -18.0), Vec3::new(6.8, 7.2, 16.0), super_gray);
    add_box(center + Vec3::new(0.0, 21.0, -14.0), Vec3::new(1.1, 10.0, 1.1), super_gray);
    add_box(center + Vec3::new(0.0, 15.5, -2.0), Vec3::new(3.2, 5.5, 5.0), deck_dark);
    // Aft helicopter hangar
    add_box(center + Vec3::new(0.0, 6.0, 12.0), Vec3::new(7.2, 5.6, 10.0), super_gray);
    // Stern helideck pad (z = +22 .. +50) + crisp white `H` & yellow perimeter lines
    add_box(center + Vec3::new(0.0, 0.35, 36.0), Vec3::new(8.8, 0.25, 13.5), deck_dark);
    add_box(center + Vec3::new(-3.2, 0.65, 36.0), Vec3::new(0.55, 0.06, 4.2), white);
    add_box(center + Vec3::new(3.2, 0.65, 36.0), Vec3::new(0.55, 0.06, 4.2), white);
    add_box(center + Vec3::new(0.0, 0.65, 36.0), Vec3::new(3.2, 0.06, 0.55), white);
    add_box(center + Vec3::new(-8.2, 0.65, 36.0), Vec3::new(0.25, 0.06, 12.5), yellow);
    add_box(center + Vec3::new(8.2, 0.65, 36.0), Vec3::new(0.25, 0.06, 12.5), yellow);
}

/// Draw taut 3D sling-load cable connecting helicopter belly hook to external cargo crate.
pub fn append_sling_load_cable(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    heli_pos: Vec3,
    cargo_pos: Vec3,
) {
    let col = [0.22, 0.24, 0.26, 1.0];
    let hook = heli_pos - Vec3::Y * 1.4;
    let top = cargo_pos + Vec3::Y * 1.2;
    lines.push((hook, top, col));
    // 4-point cargo sling harness straps
    for &(dx, dz) in &[(-1.2f32, -1.2f32), (1.2, -1.2), (1.2, 1.2), (-1.2, 1.2)] {
        lines.push((top + Vec3::Y * 1.6, cargo_pos + Vec3::new(dx, 1.15, dz), [0.95, 0.78, 0.14, 1.0]));
    }
}

/// Draw the iconic X-Plane 10/11 3D Flight Path Trajectory Ribbon (`Ctrl+P`) from `(center_pos, wing_right)` samples.
pub fn append_flight_path_ribbon(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    samples: &[(Vec3, Vec3)],
) {
    if samples.len() < 2 {
        return;
    }
    let magenta = [0.96, 0.24, 0.82, 0.92];
    let cyan = [0.16, 0.88, 1.0, 0.88];
    let cross_col = [0.62, 0.45, 0.98, 0.55];
    for w in samples.windows(2) {
        let (p0, r0) = w[0];
        let (p1, r1) = w[1];
        // Centerline spine + left/right wingtip ribbon rails + bank cross-ribs
        lines.push((p0, p1, magenta));
        lines.push((p0 - r0, p1 - r1, cyan));
        lines.push((p0 + r0, p1 + r1, cyan));
        lines.push((p0 - r0, p0 + r0, cross_col));
    }
}

/// Draw X-Plane 10/11 3D ILS Glideslope Approach Gates ("Highway in the Sky") along a 3.0° glideslope.
pub fn append_ils_approach_gates(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    rwy_threshold: Vec3,
    approach_dir: Vec3,
    gate_count: usize,
) {
    let dir = Vec3::new(approach_dir.x, 0.0, approach_dir.z).normalize_or_zero();
    if dir.length_squared() < 0.01 {
        return;
    }
    let right = Vec3::new(-dir.z, 0.0, dir.x);
    let slope = 3.0_f32.to_radians().tan();
    for g in 1..=gate_count {
        let dist = g as f32 * 220.0;
        let alt = 14.0 + dist * slope;
        let center = rwy_threshold - dir * dist + Vec3::Y * alt;
        let hw = 26.0 + g as f32 * 3.0;
        let hh = 15.0 + g as f32 * 1.8;
        let col = if g % 2 == 0 {
            [0.14, 0.96, 0.56, 0.92] // glowing emerald ILS gate
        } else {
            [0.20, 0.88, 1.0, 0.92] // glowing cyan ILS gate
        };
        let bl = center - right * hw - Vec3::Y * hh;
        let br = center + right * hw - Vec3::Y * hh;
        let tr = center + right * hw + Vec3::Y * hh;
        let tl = center - right * hw + Vec3::Y * hh;
        lines.push((bl, br, col));
        lines.push((br, tr, col));
        lines.push((tr, tl, col));
        lines.push((tl, bl, col));
        // Bottom centerline lead-in tick
        lines.push((center - Vec3::Y * hh, center - Vec3::Y * (hh + 6.0), [0.98, 0.84, 0.22, 0.9]));
    }
}

/// Append iconic X-Plane 10/11 `Ctrl+M` 3D Blade-Element Aerodynamic Force Vectors
/// (green elliptical Lift vectors, red Drag vectors, and cyan wing-station spar ticks)
/// along the aircraft's left/right wings and horizontal stabilizer.
pub fn append_blade_element_force_vectors(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    ac_pos: Vec3,
    ac_rot: Quat,
    wing_span_m: f32,
    lift_scale: f32,
    drag_scale: f32,
) {
    let right = ac_rot * Vec3::X;
    let up = ac_rot * Vec3::Y;
    let aft = ac_rot * Vec3::Z;
    let half_span = (wing_span_m * 0.5).max(3.0);
    let lift_col = [0.16, 0.98, 0.44, 0.96];
    let drag_col = [1.0, 0.24, 0.22, 0.96];
    let spar_col = [0.22, 0.88, 1.0, 0.85];
    let tail_col = [0.98, 0.84, 0.20, 0.92];

    // Wing spar baseline
    lines.push((ac_pos - right * half_span, ac_pos + right * half_span, spar_col));

    // 10 stations per wing (left & right) with realistic elliptical lift distribution
    for side in [-1.0_f32, 1.0_f32] {
        for s in 1..=10 {
            let frac = s as f32 / 10.5;
            let span_pos = ac_pos + right * (side * frac * half_span);
            let ellip = (1.0 - frac * frac).max(0.08).sqrt();
            let lift_len = (2.8 * ellip * lift_scale).clamp(0.4, 9.5);
            let drag_len = (1.35 * (0.45 + 0.55 * frac) * drag_scale).clamp(0.25, 6.0);
            let lift_tip = span_pos + up * lift_len;
            let drag_tip = span_pos + aft * drag_len;
            lines.push((span_pos, lift_tip, lift_col));
            lines.push((span_pos, drag_tip, drag_col));
        }
    }

    // Horizontal stabilizer tail-force stations
    let tail_center = ac_pos + aft * (half_span * 0.62) + up * 0.35;
    let tail_half = half_span * 0.30;
    for side in [-1.0_f32, 1.0_f32] {
        for s in 1..=2 {
            let frac = s as f32 / 2.2;
            let p = tail_center + right * (side * frac * tail_half);
            lines.push((p, p + up * (1.2 * lift_scale).clamp(0.3, 4.0), tail_col));
        }
    }
}

/// Append iconic X-Plane 10/11 `Ctrl+M` (Cycle 2) 3D Counter-Rotating Wingtip Wake Vortex Spirals
/// streaming behind both wingtips with realistic core expansion and downwash sinking.
pub fn append_wingtip_vortex_spirals(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    ac_pos: Vec3,
    ac_rot: Quat,
    wing_span_m: f32,
    trail_len_m: f32,
    time_sec: f32,
) {
    let right = ac_rot * Vec3::X;
    let up = ac_rot * Vec3::Y;
    let aft = ac_rot * Vec3::Z;
    let half_span = (wing_span_m * 0.5).max(3.0);
    let segs = 36usize;

    for (side, col) in [
        (-1.0_f32, [1.0, 0.34, 0.24, 0.92]),  // left wingtip: glowing red-orange clockwise vortex
        (1.0_f32, [0.20, 0.88, 1.0, 0.92]),   // right wingtip: glowing cyan counter-clockwise vortex
    ] {
        let tip = ac_pos + right * (side * half_span);
        let mut prev: Option<Vec3> = None;
        for i in 0..=segs {
            let t = i as f32 / segs as f32;
            let dist = t * trail_len_m;
            let radius = 0.22 + t * 1.45;
            let theta = side * (t * 22.0 - time_sec * 8.0);
            let downwash = -t * t * 3.8;
            let p = tip
                + aft * dist
                + right * (theta.cos() * radius)
                + up * (theta.sin() * radius + downwash);
            if let Some(p0) = prev {
                let fade = (1.0 - t * 0.65).clamp(0.2, 1.0);
                lines.push((p0, p, [col[0], col[1], col[2], col[3] * fade]));
            }
            prev = Some(p);
        }
    }
}

/// Append authentic 1:1 X-Plane 10 `Ctrl+M` (`Special -> Show Flight Model`) 3D Blade-Element
/// aerodynamic force vectors directly onto every `.acf` wing element and engine mount:
/// - **Green (`#22FF55`)**: Spanwise element Lift vectors (+normal) with elliptical distribution & aileron/flap delta.
/// - **Red (`#FF3344`)**: Element Drag vectors (+Z aft).
/// - **Cyan (`#33DDFF`)**: Per-engine Thrust vectors (-Z forward).
pub fn append_flight_model_vectors_3d(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    acf: &AcfAircraft,
    aircraft_pos: Vec3,
    aircraft_rot: Quat,
    dr: &DataRefStore,
) {
    let ias_kts = dr.get("sim/flightmodel/position/indicated_airspeed").max(15.0);
    let alpha_deg = dr.get("sim/flightmodel/position/alpha");
    let roll_cmd = dr.get("sim/joystick/yoke_roll_ratio");
    let pitch_cmd = dr.get("sim/joystick/yoke_pitch_ratio");
    let yaw_cmd = dr.get("sim/joystick/yoke_heading_ratio");
    let flap_rat = dr.get("sim/cockpit2/controls/flap_ratio").clamp(0.0, 1.0);
    let throt = dr.get("sim/cockpit2/engine/actuators/throttle_ratio[0]").max(0.25);

    let lift_col = [0.18, 1.0, 0.36, 0.96];
    let drag_col = [1.0, 0.24, 0.28, 0.95];
    let thrust_col = [0.22, 0.88, 1.0, 0.98];
    let side_col = [1.0, 0.86, 0.22, 0.94];

    let q_scale = (ias_kts / 110.0).clamp(0.35, 2.2);
    let push_arrow = |out: &mut Vec<(Vec3, Vec3, [f32; 4])>, p0: Vec3, dir_world: Vec3, col: [f32; 4]| {
        let len = dir_world.length();
        if len < 0.08 {
            return;
        }
        let p1 = p0 + dir_world;
        let u = dir_world / len;
        let ref_up = if u.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
        let side = u.cross(ref_up).normalize_or_zero();
        let perp = side.cross(u).normalize_or_zero();
        // Thickened shaft (central + 2 micro-offset strands for crisp MSAA readability)
        out.push((p0, p1, col));
        out.push((p0 + side * 0.03, p1 + side * 0.03, col));
        out.push((p0 - side * 0.03, p1 - side * 0.03, col));
        // 4-barb 3D arrowhead
        let head = (len * 0.22).clamp(0.14, 0.65);
        let spread = head * 0.42;
        let base = p1 - u * head;
        out.push((p1, base + side * spread, col));
        out.push((p1, base - side * spread, col));
        out.push((p1, base + perp * spread, col));
        out.push((p1, base - perp * spread, col));
    };

    for wing in &acf.wings {
        let n_el = wing.elements.clamp(2, 10);
        let dih = wing.dihedral_deg.to_radians();
        let swp = wing.sweep_deg.to_radians();
        let span_dir = Vec3::new(
            wing.side_mult * dih.cos() * swp.cos(),
            dih.sin(),
            swp.sin(),
        )
        .normalize_or_zero();
        let is_vstab = wing.dihedral_deg.abs() > 60.0;
        let normal_local = if is_vstab {
            Vec3::X
        } else {
            Vec3::new(-wing.side_mult * dih.sin(), dih.cos(), 0.0).normalize_or_zero()
        };

        for e in 0..n_el {
            let frac = (e as f32 + 0.5) / n_el as f32;
            let el_local = (wing.root_pos_m - acf.cg_m) + span_dir * (wing.semi_len_m * frac);
            let el_world = aircraft_pos + aircraft_rot * el_local;
            let chord = wing.root_chord_m + (wing.tip_chord_m - wing.root_chord_m) * frac;
            let ellip = (1.0 - (frac * 0.92).powi(2)).max(0.18).sqrt();

            let has_ail = wing.aileron_mask.get(e).copied().unwrap_or(false);
            let has_elv = wing.elevator_mask.get(e).copied().unwrap_or(false);
            let has_rud = wing.rudder_mask.get(e).copied().unwrap_or(false);
            let has_flp = wing.flap_mask.get(e).copied().unwrap_or(false);

            if is_vstab {
                let side_mag = (0.35 + yaw_cmd.abs() * 1.4 + if has_rud { 0.45 } else { 0.0 })
                    * chord
                    * q_scale
                    * ellip
                    * 0.65;
                let sgn = if yaw_cmd.abs() > 0.02 { yaw_cmd.signum() } else { 1.0 };
                push_arrow(lines, el_world, aircraft_rot * (normal_local * side_mag * sgn), side_col);
            } else {
                let cl_local = (0.55
                    + alpha_deg.clamp(-6.0, 16.0) * 0.08
                    + if has_flp { flap_rat * 0.65 } else { 0.0 }
                    + if has_ail { -wing.side_mult * roll_cmd * 0.55 } else { 0.0 }
                    + if has_elv { -pitch_cmd * 0.55 } else { 0.0 })
                .clamp(-1.2, 2.4);
                let lift_len = cl_local * chord * q_scale * ellip * 1.35;
                push_arrow(lines, el_world, aircraft_rot * (normal_local * lift_len), lift_col);
            }

            let drag_len = (0.38 + if has_flp { flap_rat * 0.45 } else { 0.0 })
                * chord
                * q_scale
                * ellip
                * 1.25;
            push_arrow(lines, el_world, aircraft_rot * (Vec3::Z * drag_len), drag_col);
        }
    }

    // Per-engine thrust vectors (-Z forward in body coordinates)
    for eng in &acf.engine_specs {
        let eng_world = aircraft_pos + aircraft_rot * (eng.pos_m - acf.cg_m);
        let thrust_len = (1.6 + throt * 2.8) * (eng.prop_radius_m.max(0.75) * 0.9);
        push_arrow(lines, eng_world, aircraft_rot * (Vec3::NEG_Z * thrust_len), thrust_col);
    }
}

/// Append a forked 3D cloud-to-ground lightning bolt (electric-white core + violet-blue plasma branches)
/// for X-Plane 10/11 thunderstorm scenes.
pub fn append_lightning_bolt_3d(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    top: Vec3,
    ground_y: f32,
    seed: u32,
) {
    let segs = 14usize;
    let core_col = [0.96, 0.98, 1.0, 1.0];
    let halo_col = [0.58, 0.72, 1.0, 0.92];
    let mut cur = top;
    let mut state = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let mut next_rand = || -> f32 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((state >> 16) as f32 / 32768.0) - 1.0
    };

    for i in 1..=segs {
        let t = i as f32 / segs as f32;
        let y = top.y + (ground_y - top.y) * t;
        let jitter = if i == segs { 0.0 } else { 42.0 * (1.0 - 0.35 * t) };
        let next = Vec3::new(
            cur.x + next_rand() * jitter,
            y,
            cur.z + next_rand() * jitter,
        );
        lines.push((cur, next, core_col));
        // Secondary offset halo filament for crisp visibility at distance
        let off = Vec3::new(3.2, 0.0, 2.2);
        lines.push((cur + off, next + off, halo_col));
        // Forked side branches on 3 mid-altitude nodes
        if i == 4 || i == 7 || i == 10 {
            let mut b0 = next;
            let b_dir_x = if i % 2 == 0 { 1.0 } else { -1.0 };
            for step in 1..=3 {
                let b1 = Vec3::new(
                    b0.x + b_dir_x * (38.0 + step as f32 * 14.0),
                    b0.y - 48.0,
                    b0.z + next_rand() * 28.0,
                );
                lines.push((b0, b1, halo_col));
                b0 = b1;
            }
        }
        cur = next;
    }
}

/// Append a glowing golden-amber 3D Rising Thermal Updraft Column (6 rising rings + 2 helical updraft streamlines)
/// for X-Plane 10/11 ASK-21 glider thermal soaring visualization.
pub fn append_thermal_updraft_column_3d(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    base: Vec3,
    height_m: f32,
    radius_m: f32,
    time_sec: f32,
) {
    let ring_count = 6usize;
    let ring_segs = 18usize;
    let ring_col = [1.0, 0.78, 0.22, 0.82];
    let spiral_col = [1.0, 0.56, 0.16, 0.90];

    for r in 0..ring_count {
        let phase = ((r as f32 / ring_count as f32) + time_sec * 0.14).fract();
        let y = base.y + phase * height_m;
        let rad = radius_m * (0.78 + 0.35 * phase);
        let fade = (1.0 - (phase - 0.5).abs() * 1.4).clamp(0.3, 1.0);
        let col = [ring_col[0], ring_col[1], ring_col[2], ring_col[3] * fade];
        for s in 0..ring_segs {
            let a0 = (s as f32 / ring_segs as f32) * std::f32::consts::TAU;
            let a1 = ((s + 1) as f32 / ring_segs as f32) * std::f32::consts::TAU;
            let p0 = Vec3::new(base.x + a0.cos() * rad, y, base.z + a0.sin() * rad);
            let p1 = Vec3::new(base.x + a1.cos() * rad, y, base.z + a1.sin() * rad);
            lines.push((p0, p1, col));
        }
    }

    // Two rising helical updraft streamlines
    let spiral_segs = 28usize;
    for strand in 0..2 {
        let offset = strand as f32 * std::f32::consts::PI;
        let mut prev: Option<Vec3> = None;
        for i in 0..=spiral_segs {
            let t = i as f32 / spiral_segs as f32;
            let ang = offset + t * 14.0 + time_sec * 1.6;
            let rad = radius_m * (0.55 + 0.35 * t);
            let p = Vec3::new(base.x + ang.cos() * rad, base.y + t * height_m, base.z + ang.sin() * rad);
            if let Some(p0) = prev {
                lines.push((p0, p, spiral_col));
            }
            prev = Some(p);
        }
    }
}

/// Append an animated flapping 3D V-wing bird flock (gulls/geese hazard near KSEA / Puget Sound).
pub fn append_bird_flock_mesh(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    center: Vec3,
    time_sec: f32,
    count: usize,
) {
    let body_col = [0.92, 0.93, 0.95, 1.0];
    let wing_tip_col = [0.22, 0.24, 0.28, 1.0];
    for b in 0..count {
        let fb = b as f32;
        let angle = fb * 0.62 + time_sec * 0.45;
        let rad = 6.0 + (fb * 2.3).sin().abs() * 14.0;
        let pos = center
            + Vec3::new(
                angle.cos() * rad,
                (fb * 1.7 + time_sec * 1.2).sin() * 4.5,
                angle.sin() * rad,
            );
        let flap = (time_sec * 8.5 + fb * 1.3).sin() * 0.55;
        let base_idx = verts.len() as u32;
        let p_c = pos;
        let p_nose = pos + Vec3::new(0.0, 0.0, -0.75);
        let p_l = pos + Vec3::new(-1.35, flap, 0.25);
        let p_r = pos + Vec3::new(1.35, flap, 0.25);
        for (p, c) in [
            (p_c, body_col),
            (p_nose, body_col),
            (p_l, wing_tip_col),
            (p_r, wing_tip_col),
        ] {
            verts.push(Vertex {
                position: p.to_array(),
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
                color: c,
            });
        }
        // Left & right double-sided wings
        idxs.extend_from_slice(&[
            base_idx, base_idx + 1, base_idx + 2,
            base_idx, base_idx + 2, base_idx + 1,
            base_idx, base_idx + 3, base_idx + 1,
            base_idx, base_idx + 1, base_idx + 3,
        ]);
    }
}

/// Draw rotating 3D dual-beam (green + white) airport beacons (`apt.dat` row `18`) and
/// synchronized pulsing red FAA obstruction strobes on surrounding high-rise towers at dusk/night.
pub fn append_airport_beacon_and_obstruction_lights(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    scene: &RunwayScene,
    time_of_day_hours: f32,
    time_sec: f32,
) {
    let is_dark = !(7.2..=17.8).contains(&time_of_day_hours);
    if !is_dark {
        return;
    }
    let green_beam = [0.16, 1.0, 0.36, 0.85];
    let white_beam = [1.0, 0.98, 0.90, 0.85];
    let red_strobe = [1.0, 0.12, 0.10, 1.0];

    // Standard FAA civil land airport beacon: 12 RPM (1.256 rad/s), alternating white & green beams
    let yaw = time_sec * 1.2566;
    let dir_w = Vec3::new(yaw.cos(), 0.09, yaw.sin()).normalize();
    let dir_g = Vec3::new(-yaw.cos(), 0.09, -yaw.sin()).normalize();
    let beam_len = 260.0_f32;

    let beacons: Vec<Vec3> = if scene.beacons.is_empty() {
        vec![Vec3::new(260.0, 26.0, 0.0)]
    } else {
        scene.beacons.iter().map(|b| b.position + Vec3::Y * 22.0).collect()
    };

    for &bpos in beacons.iter().take(4) {
        // Fan of 5 rays per beam for a crisp volumetric searchlight cone
        for k in -2..=2 {
            let spread = k as f32 * 0.022;
            let side = Vec3::new(-dir_w.z, 0.0, dir_w.x);
            let rw = (dir_w + side * spread).normalize();
            let rg = (dir_g - side * spread).normalize();
            lines.push((bpos, bpos + rw * beam_len, white_beam));
            lines.push((bpos, bpos + rg * beam_len, green_beam));
        }
        // Bright lantern core
        lines.push((bpos - Vec3::Y * 2.0, bpos + Vec3::Y * 2.0, white_beam));
    }

    // Synchronized pulsing red FAA obstruction beacons atop Seattle skyline / ATC towers
    let pulse = (time_sec * 2.5).sin();
    if pulse > -0.15 {
        let r = 1.6 + pulse.max(0.0) * 1.4;
        for &(x, y, z) in &[
            (280.0, 58.0, 40.0),
            (920.0, 72.0, -420.0),
            (1140.0, 88.0, 180.0),
            (1380.0, 96.0, -180.0),
            (1560.0, 84.0, 520.0),
            (-620.0, 65.0, -340.0),
        ] {
            let p = Vec3::new(x, y, z);
            lines.push((p - Vec3::X * r, p + Vec3::X * r, red_strobe));
            lines.push((p - Vec3::Y * r, p + Vec3::Y * r, red_strobe));
            lines.push((p - Vec3::Z * r, p + Vec3::Z * r, red_strobe));
        }
    }
}

/// Draw a realistic 3D catenary tow-rope stretching from a glider's nose hook to the winch/towplane.
pub fn append_glider_tow_rope(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    hook_world: Vec3,
    anchor_world: Vec3,
) {
    let dist = (anchor_world - hook_world).length();
    if dist < 2.0 {
        return;
    }
    let segs = 18usize;
    let sag_max = (dist * 0.045).clamp(0.5, 14.0);
    let col = [0.95, 0.88, 0.35, 0.92];
    let mut prev = hook_world;
    for i in 1..=segs {
        let t = i as f32 / segs as f32;
        let sag = 4.0 * t * (1.0 - t) * sag_max;
        let cur = hook_world.lerp(anchor_world, t) - Vec3::Y * sag;
        lines.push((prev, cur, col));
        prev = cur;
    }
}

/// Draw illuminated USS Nimitz carrier deck perimeter lights & live optical IFLOLS ("Meatball")
/// glide-slope lens (green horizontal datum lights + vertical amber/red ball at 3.5° nominal).
pub fn append_carrier_deck_and_iflols_lights(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    aircraft_pos: Vec3,
    time_of_day_hours: f32,
) {
    let deck = CARRIER_DECK_POS;
    let is_dark = !(7.5..=17.5).contains(&time_of_day_hours);
    let r = if is_dark { 1.4 } else { 0.85 };
    let add_pt = |lines: &mut Vec<(Vec3, Vec3, [f32; 4])>, p: Vec3, sz: f32, c: [f32; 4]| {
        lines.push((p - Vec3::X * sz, p + Vec3::X * sz, c));
        lines.push((p - Vec3::Y * sz, p + Vec3::Y * sz, c));
        lines.push((p - Vec3::Z * sz, p + Vec3::Z * sz, c));
    };

    let green = [0.12, 1.0, 0.32, 1.0];
    let amber = [1.0, 0.72, 0.10, 1.0];
    let red = [1.0, 0.14, 0.12, 1.0];
    let white = [1.0, 0.98, 0.90, 1.0];

    // Port-side IFLOLS "Meatball" optical lens box
    let lens_origin = deck + Vec3::new(-32.0, 4.2, -10.0);
    // Horizontal green datum bar (left & right of center cell)
    for k in [-4, -3, -2, 2, 3, 4] {
        add_pt(lines, lens_origin + Vec3::X * (k as f32 * 1.4), r * 1.1, green);
    }
    // Live glide-slope angle from stern approach (+Z looking toward -Z)
    let to_ac = aircraft_pos - (deck + Vec3::new(0.0, 0.0, 80.0));
    let horiz = Vec3::new(to_ac.x, 0.0, to_ac.z).length().max(25.0);
    let gs_deg = (to_ac.y.max(0.0) / horiz).atan().to_degrees();
    let gs_err = (gs_deg - 3.5).clamp(-1.8, 1.8);
    let ball_col = if gs_err < -0.9 { red } else { amber };
    add_pt(lines, lens_origin + Vec3::Y * (gs_err * 2.2), r * 1.8, ball_col);

    // Deck edge white/red perimeter lights & centerline landing strip lights
    if is_dark {
        for iz in -8..=8 {
            let z = iz as f32 * 18.0;
            add_pt(lines, deck + Vec3::new(-30.0, 0.7, z), r * 0.85, red);
            add_pt(lines, deck + Vec3::new(30.0, 0.7, z), r * 0.85, white);
            add_pt(lines, deck + Vec3::new(-4.0, 0.5, z), r * 0.7, amber);
        }
        // Stern round-down drop lights (vertical white/amber line)
        for iy in 0..5 {
            add_pt(lines, deck + Vec3::new(-4.0, -(iy as f32) * 2.8, 152.0), r * 0.95, white);
        }
    }
}

/// Draw warm-amber highway streetlights and animated moving 3D car headlights/taillights along road segments.
pub fn append_highway_lights_for_segments(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    segments: &[(Vec3, Vec3)],
    aircraft_pos: Vec3,
    time_of_day_hours: f32,
    time_sec: f32,
) {
    let is_dusk_or_night = !(7.2..=17.8).contains(&time_of_day_hours);
    if !is_dusk_or_night || segments.is_empty() {
        return;
    }
    let amber = [1.0, 0.72, 0.26, 1.0];
    let head = [1.0, 0.98, 0.90, 1.0];
    let tail = [1.0, 0.12, 0.10, 1.0];

    let add_dot = |lines: &mut Vec<(Vec3, Vec3, [f32; 4])>, p: Vec3, r: f32, c: [f32; 4]| {
        lines.push((p - Vec3::X * r, p + Vec3::X * r, c));
        lines.push((p - Vec3::Y * r, p + Vec3::Y * r, c));
        lines.push((p - Vec3::Z * r, p + Vec3::Z * r, c));
    };

    for (idx, &(a, b)) in segments.iter().enumerate() {
        let mid = (a + b) * 0.5;
        let dist = (mid - aircraft_pos).length();
        if dist > 4500.0 {
            continue;
        }
        let d = b - a;
        let len = d.length().max(1.0);
        let fwd = d / len;
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let lamp_r = (dist / 320.0).clamp(0.75, 2.6);

        // Warm-amber streetlights on alternating sides every segment
        let side = if idx % 2 == 0 { 1.0 } else { -1.0 };
        add_dot(lines, a + right * (side * 8.0) + Vec3::Y * 7.5, lamp_r, amber);

        // Animated moving cars on both opposing lanes
        let phase_f = (time_sec * 0.22 + (idx as f32 * 0.37)).fract();
        let phase_r = (1.0 - (time_sec * 0.19 + (idx as f32 * 0.53)).fract()).clamp(0.0, 1.0);
        let car_f = a + d * phase_f + right * 4.0 + Vec3::Y * 1.1;
        let car_r = a + d * phase_r - right * 4.0 + Vec3::Y * 1.1;
        let car_r_sz = (dist / 360.0).clamp(0.65, 2.2);
        // Forward-lane car: white headlights + red taillights
        add_dot(lines, car_f + fwd * 2.2, car_r_sz, head);
        add_dot(lines, car_f - fwd * 2.2, car_r_sz * 0.9, tail);
        // Reverse-lane car: white headlights facing backward + red taillights
        add_dot(lines, car_r - fwd * 2.2, car_r_sz, head);
        add_dot(lines, car_r + fwd * 2.2, car_r_sz * 0.9, tail);
    }
}

/// Draw bold 3D painted FAA/ICAO runway designator numbers (`16L`, `34R`, `16C`) on both ends of a runway.
fn append_runway_designator_glyphs(
    mark_verts: &mut Vec<Vertex>,
    mark_idxs: &mut Vec<u32>,
    end1: Vec3,
    end2: Vec3,
    width: f32,
    end1_name: &str,
    end2_name: &str,
) {
    let delta = Vec3::new(end2.x - end1.x, 0.0, end2.z - end1.z);
    let len = delta.length();
    if len < 300.0 {
        return;
    }
    let fwd = delta / len;
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let white = [0.95, 0.95, 0.93, 1.0];

    let mut draw_char = |ch: char, origin: Vec3, cfwd: Vec3, cright: Vec3, cw: f32, ch_h: f32| {
        let t = (cw * 0.22).max(0.7);
        let mut bar = |u0: f32, v0: f32, u1: f32, v1: f32| {
            let p0 = origin + cright * (u0 * cw) + cfwd * (v0 * ch_h) + Vec3::Y * 0.046;
            let p1 = origin + cright * (u1 * cw) + cfwd * (v0 * ch_h) + Vec3::Y * 0.046;
            let p2 = origin + cright * (u1 * cw) + cfwd * (v1 * ch_h) + Vec3::Y * 0.046;
            let p3 = origin + cright * (u0 * cw) + cfwd * (v1 * ch_h) + Vec3::Y * 0.046;
            push_quad(mark_verts, mark_idxs, p0, p1, p2, p3, white);
        };
        let th = t / cw;
        let tv = t / ch_h;
        match ch {
            '0' => { bar(0.0, 0.0, 1.0, tv); bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.0, th, 1.0); bar(1.0 - th, 0.0, 1.0, 1.0); }
            '1' => { bar(0.5 - th * 0.5, 0.0, 0.5 + th * 0.5, 1.0); bar(0.25, 0.0, 0.75, tv); }
            '2' => { bar(0.0, 1.0 - tv, 1.0, 1.0); bar(1.0 - th, 0.5, 1.0, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(0.0, 0.0, th, 0.5); bar(0.0, 0.0, 1.0, tv); }
            '3' => { bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(0.0, 0.0, 1.0, tv); bar(1.0 - th, 0.0, 1.0, 1.0); }
            '4' => { bar(0.0, 0.5, th, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(1.0 - th, 0.0, 1.0, 1.0); }
            '5' => { bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.5, th, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(1.0 - th, 0.0, 1.0, 0.5); bar(0.0, 0.0, 1.0, tv); }
            '6' => { bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.0, th, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(1.0 - th, 0.0, 1.0, 0.5); bar(0.0, 0.0, 1.0, tv); }
            '7' => { bar(0.0, 1.0 - tv, 1.0, 1.0); bar(1.0 - th, 0.0, 1.0, 1.0); }
            '8' => { bar(0.0, 0.0, 1.0, tv); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.0, th, 1.0); bar(1.0 - th, 0.0, 1.0, 1.0); }
            '9' => { bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.5, th, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(1.0 - th, 0.0, 1.0, 1.0); bar(0.0, 0.0, 1.0, tv); }
            'L' => { bar(0.0, 0.0, th, 1.0); bar(0.0, 0.0, 1.0, tv); }
            'R' => { bar(0.0, 0.0, th, 1.0); bar(0.0, 1.0 - tv, 1.0, 1.0); bar(1.0 - th, 0.5, 1.0, 1.0); bar(0.0, 0.5 - tv * 0.5, 1.0, 0.5 + tv * 0.5); bar(0.65, 0.0, 1.0, 0.5); }
            'C' => { bar(0.0, 0.0, th, 1.0); bar(0.0, 1.0 - tv, 1.0, 1.0); bar(0.0, 0.0, 1.0, tv); }
            _ => {}
        }
    };

    let cw = (width * 0.14).clamp(4.0, 7.5);
    let ch_h = (cw * 2.1).clamp(9.0, 16.0);
    let gap = cw * 0.35;

    for (start_pt, cfwd, cright, label) in [
        (end1 + fwd * 44.0, fwd, right, end1_name),
        (end2 - fwd * 44.0, -fwd, -right, end2_name),
    ] {
        let chars: Vec<char> = label.trim().to_ascii_uppercase().chars().collect();
        if chars.is_empty() {
            continue;
        }
        let total_w = chars.len() as f32 * cw + (chars.len().saturating_sub(1)) as f32 * gap;
        for (i, ch) in chars.into_iter().enumerate() {
            let x_off = -total_w * 0.5 + i as f32 * (cw + gap);
            draw_char(ch, start_pt + cright * x_off, cfwd, cright, cw, ch_h);
        }
    }
}

/// Append 3D animated falling rain streaks (or snow flakes when `oat_c < 1.0`) in a 45m box
/// around `camera_pos` driven by `precipitation` (`0..1`) and `time_sec`.
pub fn append_weather_precip_lines(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    camera_pos: Vec3,
    aircraft_fwd: Vec3,
    precipitation: f32,
    oat_c: f32,
    time_sec: f32,
) {
    if precipitation < 0.08 {
        return;
    }
    let is_snow = oat_c < 1.0;
    let count = (precipitation.clamp(0.0, 1.0) * 180.0) as usize;
    let col = if is_snow {
        [0.95, 0.97, 1.0, 0.78]
    } else {
        [0.74, 0.84, 0.96, 0.55]
    };
    let streak_vec = if is_snow {
        Vec3::new(0.08, -0.22, 0.08)
    } else {
        -aircraft_fwd * 1.35 + Vec3::new(0.0, -1.65, 0.0)
    };
    let fall_speed = if is_snow { 4.0 } else { 24.0 };

    for i in 0..count {
        let f = i as f32;
        let rx = ((f * 12.9898).sin() * 43_758.547).fract() - 0.5;
        let ry = ((f * 78.233 + time_sec * fall_speed * 0.06).fract()) - 0.5;
        let rz = ((f * 37.719).sin() * 29_113.31).fract() - 0.5;
        let p = camera_pos + Vec3::new(rx * 44.0, ry * 24.0, rz * 44.0);
        lines.push((p, p + streak_vec, col));
    }
}

/// Live 3D Ground Services state around the aircraft at the gate.
#[derive(Debug, Clone, Copy)]
pub struct GroundServiceVisuals {
    pub aircraft_pos: Vec3,
    pub aircraft_rot: Quat,
    pub pushback_active: bool,
    /// `0.0` = retracted at terminal, `1.0` = docked at L1 cabin door.
    pub jetway_ratio: f32,
    pub gpu_active: bool,
}

fn build_ground_services_geometry(gs: &GroundServiceVisuals) -> (Vec<Vertex>, Vec<u32>) {
    let mut verts = Vec::new();
    let mut idxs = Vec::new();
    let p0 = gs.aircraft_pos;
    let rot = gs.aircraft_rot;
    let fwd = (rot * Vec3::NEG_Z).normalize_or_zero();
    let right = (rot * Vec3::X).normalize_or_zero();
    let ground_y = p0.y - 2.6; // runway/apron tarmac below CG

    let mut add_box = |center_world: Vec3, half: Vec3, color: [f32; 4]| {
        let base = verts.len() as u32;
        let corners = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ];
        let faces: [([usize; 4], Vec3); 6] = [
            ([0, 1, 2, 3], Vec3::NEG_Z),
            ([5, 4, 7, 6], Vec3::Z),
            ([4, 0, 3, 7], Vec3::NEG_X),
            ([1, 5, 6, 2], Vec3::X),
            ([3, 2, 6, 7], Vec3::Y),
            ([4, 5, 1, 0], Vec3::NEG_Y),
        ];
        for (idx4, n_loc) in faces {
            let n_w = (rot * n_loc).normalize_or_zero();
            let vbase = verts.len() as u32;
            for &ci in &idx4 {
                let pw = center_world + rot * corners[ci];
                verts.push(Vertex {
                    position: pw.to_array(),
                    normal: n_w.to_array(),
                    uv: [0.5, 0.5],
                    color,
                });
            }
            idxs.extend_from_slice(&[vbase, vbase + 1, vbase + 2, vbase, vbase + 2, vbase + 3]);
        }
        let _ = base;
    };

    // 1. 3D Pushback Tug + Towbar ahead of nose gear
    if gs.pushback_active {
        let tug_c = Vec3::new(p0.x, ground_y + 0.85, p0.z) + fwd * 19.5;
        add_box(tug_c, Vec3::new(1.35, 0.72, 2.4), [0.96, 0.76, 0.12, 1.0]); // yellow tractor body
        add_box(tug_c + Vec3::Y * 0.85 + fwd * 0.5, Vec3::new(1.15, 0.45, 1.05), [0.92, 0.94, 0.96, 1.0]); // white cab
        add_box(tug_c + Vec3::Y * 1.42 + fwd * 0.5, Vec3::new(0.18, 0.16, 0.18), [1.0, 0.48, 0.05, 1.0]); // amber beacon
        // Towbar connecting tug to nose wheel
        add_box(Vec3::new(p0.x, ground_y + 0.35, p0.z) + fwd * 15.6, Vec3::new(0.12, 0.12, 2.2), [0.94, 0.22, 0.18, 1.0]);
    }

    // 2. 3D Articulated Jetway Bridge docking to L1 cabin door (-right, +fwd)
    let j_ratio = gs.jetway_ratio.clamp(0.0, 1.0);
    if j_ratio > 0.02 {
        let l1_door = Vec3::new(p0.x, ground_y + 3.4, p0.z) + fwd * 10.5 - right * 2.1;
        let retract_offset = (1.0 - j_ratio) * 6.5;
        let cab_pos = l1_door - right * (1.2 + retract_offset);
        // Rubber docking canopy + cab
        add_box(cab_pos + right * 0.9, Vec3::new(0.65, 1.35, 1.15), [0.18, 0.20, 0.24, 1.0]);
        add_box(cab_pos, Vec3::new(1.3, 1.45, 1.35), [0.84, 0.86, 0.89, 1.0]);
        // Telescoping tunnel extending out to terminal rotunda
        let tunnel_len = 8.5 + j_ratio * 4.0;
        let tunnel_mid = cab_pos - right * (tunnel_len * 0.5 + 1.1);
        add_box(tunnel_mid, Vec3::new(tunnel_len * 0.5, 1.35, 1.18), [0.76, 0.80, 0.85, 1.0]);
        // Support column & bogie wheels
        let wheel_base = Vec3::new(cab_pos.x - right.x * 2.5, ground_y + 1.1, cab_pos.z - right.z * 2.5);
        add_box(wheel_base, Vec3::new(0.35, 1.1, 0.35), [0.35, 0.38, 0.42, 1.0]);
        add_box(wheel_base - Vec3::Y * 0.75, Vec3::new(0.55, 0.38, 0.95), [0.16, 0.17, 0.19, 1.0]);
    }

    // 3. 3D GPU (Ground Power Unit) Cart right of nose
    if gs.gpu_active {
        let gpu_c = Vec3::new(p0.x, ground_y + 0.72, p0.z) + fwd * 14.5 + right * 5.2;
        add_box(gpu_c, Vec3::new(0.95, 0.65, 1.45), [0.18, 0.52, 0.86, 1.0]); // blue GPU generator
        add_box(gpu_c - right * 1.9 - Vec3::Y * 0.55, Vec3::new(1.8, 0.08, 0.08), [0.96, 0.82, 0.12, 1.0]); // yellow power cable
    }

    (verts, idxs)
}

fn append_extruded_facade(
    verts: &mut Vec<Vertex>,
    idxs: &mut Vec<u32>,
    ring: &[Vec3],
    height_m: f32,
    variant: usize,
) {
    if ring.len() < 3 {
        return;
    }
    let palette = [
        [0.92, 0.88, 0.84, 1.0], // warm stone / concrete
        [0.86, 0.68, 0.56, 1.0], // terracotta / red-brick apartment block
        [0.78, 0.84, 0.90, 1.0], // glass office tower
        [0.95, 0.92, 0.85, 1.0], // cream / beige commercial
        [0.80, 0.60, 0.48, 1.0], // brick mid-rise
    ];
    let wall_col = palette[variant % palette.len()];
    let roof_col = [0.38, 0.40, 0.43, 1.0];

    let n = ring.len();
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        let edge = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
        let edge_len = edge.length();
        if edge_len < 0.5 {
            continue;
        }
        let normal = Vec3::new(-edge.z / edge_len, 0.0, edge.x / edge_len);
        let base = verts.len() as u32;
        let a_top = Vec3::new(a.x, a.y + height_m, a.z);
        let b_top = Vec3::new(b.x, b.y + height_m, b.z);
        let u_rep = (edge_len / 18.0).clamp(0.5, 4.0);
        let v_rep = (height_m / 24.0).clamp(0.5, 4.0);
        for (p, uv) in [
            (a, [0.0, v_rep]),
            (b, [u_rep, v_rep]),
            (b_top, [u_rep, 0.0]),
            (a_top, [0.0, 0.0]),
        ] {
            verts.push(Vertex {
                position: p.to_array(),
                normal: normal.to_array(),
                uv,
                color: wall_col,
            });
        }
        idxs.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    // Flat roof fan
    let roof_base = verts.len() as u32;
    for p in ring {
        verts.push(Vertex {
            position: [p.x, p.y + height_m, p.z],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            color: roof_col,
        });
    }
    for i in 1..(n as u32 - 1) {
        idxs.extend_from_slice(&[roof_base, roof_base + i, roof_base + i + 1]);
    }
}

fn dist_pt_seg_xz(px: f32, pz: f32, a: Vec3, b: Vec3) -> f32 {
    let abx = b.x - a.x;
    let abz = b.z - a.z;
    let apx = px - a.x;
    let apz = pz - a.z;
    let len_sq = (abx * abx + abz * abz).max(1e-4);
    let t = ((apx * abx + apz * abz) / len_sq).clamp(0.0, 1.0);
    let cx = a.x + abx * t;
    let cz = a.z + abz * t;
    ((px - cx).powi(2) + (pz - cz).powi(2)).sqrt()
}

fn append_aircraft_carrier_mesh(verts: &mut Vec<Vertex>, idxs: &mut Vec<u32>, center: Vec3) {
    let mut push_box = |c: Vec3, half: Vec3, col: [f32; 4]| {
        let min = c - half;
        let max = c + half;
        let faces: [([Vec3; 4], Vec3); 6] = [
            (
                [
                    Vec3::new(min.x, max.y, min.z),
                    Vec3::new(max.x, max.y, min.z),
                    Vec3::new(max.x, max.y, max.z),
                    Vec3::new(min.x, max.y, max.z),
                ],
                Vec3::Y,
            ),
            (
                [
                    Vec3::new(min.x, min.y, min.z),
                    Vec3::new(max.x, min.y, min.z),
                    Vec3::new(max.x, max.y, min.z),
                    Vec3::new(min.x, max.y, min.z),
                ],
                Vec3::NEG_Z,
            ),
            (
                [
                    Vec3::new(max.x, min.y, max.z),
                    Vec3::new(min.x, min.y, max.z),
                    Vec3::new(min.x, max.y, max.z),
                    Vec3::new(max.x, max.y, max.z),
                ],
                Vec3::Z,
            ),
            (
                [
                    Vec3::new(min.x, min.y, max.z),
                    Vec3::new(min.x, min.y, min.z),
                    Vec3::new(min.x, max.y, min.z),
                    Vec3::new(min.x, max.y, max.z),
                ],
                Vec3::NEG_X,
            ),
            (
                [
                    Vec3::new(max.x, min.y, min.z),
                    Vec3::new(max.x, min.y, max.z),
                    Vec3::new(max.x, max.y, max.z),
                    Vec3::new(max.x, max.y, min.z),
                ],
                Vec3::X,
            ),
            (
                [
                    Vec3::new(min.x, min.y, max.z),
                    Vec3::new(max.x, min.y, max.z),
                    Vec3::new(max.x, min.y, min.z),
                    Vec3::new(min.x, min.y, min.z),
                ],
                Vec3::NEG_Y,
            ),
        ];
        for (pts, n) in faces {
            let b = verts.len() as u32;
            for p in pts {
                verts.push(Vertex {
                    position: p.to_array(),
                    normal: n.to_array(),
                    uv: [0.0, 0.0],
                    color: col,
                });
            }
            idxs.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    };

    // 1. Armored Navy-grey hull (waterline 0m -> deck 18.5m)
    push_box(
        Vec3::new(center.x, 9.25, center.z),
        Vec3::new(26.0, 9.25, 152.0),
        [0.36, 0.39, 0.43, 1.0],
    );
    // 2. Dark non-skid steel flight deck (330m × 76m, top at center.y = 20.0m)
    push_box(
        Vec3::new(center.x, center.y - 0.75, center.z),
        Vec3::new(38.0, 0.75, 165.0),
        [0.16, 0.17, 0.19, 1.0],
    );
    // 3. Starboard Island Superstructure & Radar Mast
    push_box(
        Vec3::new(center.x + 29.0, center.y + 11.0, center.z + 25.0),
        Vec3::new(6.5, 11.0, 22.0),
        [0.44, 0.47, 0.52, 1.0],
    );
    push_box(
        Vec3::new(center.x + 29.0, center.y + 26.0, center.z + 20.0),
        Vec3::new(2.2, 5.0, 4.0),
        [0.54, 0.57, 0.62, 1.0],
    );
    // 4. Crisp white centerline & yellow foul-line markings on deck
    push_box(
        Vec3::new(center.x - 4.0, center.y + 0.04, center.z),
        Vec3::new(0.6, 0.04, 152.0),
        [0.94, 0.94, 0.92, 1.0],
    );
    push_box(
        Vec3::new(center.x + 17.0, center.y + 0.04, center.z),
        Vec3::new(0.45, 0.04, 154.0),
        [0.96, 0.78, 0.12, 1.0],
    );
    push_box(
        Vec3::new(center.x - 24.0, center.y + 0.04, center.z),
        Vec3::new(0.45, 0.04, 154.0),
        [0.96, 0.78, 0.12, 1.0],
    );
    // 5. Four steel arrestor wires across the aft landing zone
    for k in 0..4 {
        let wz = center.z + 72.0 + (k as f32) * 14.0;
        push_box(
            Vec3::new(center.x - 4.0, center.y + 0.07, wz),
            Vec3::new(18.0, 0.06, 0.22),
            [0.72, 0.74, 0.78, 1.0],
        );
    }
}

type TrafficLight = (Vec3, f32, [f32; 4]);

/// Build shaded 3D airliner & GA meshes + wingtip nav/beacon HDR light positions for traffic aircraft.
fn build_traffic_aircraft_geometry(
    list: &[TrafficAircraftInstance],
) -> (Vec<Vertex>, Vec<u32>, Vec<TrafficLight>) {
    let mut verts = Vec::with_capacity(list.len() * 144);
    let mut idxs = Vec::with_capacity(list.len() * 216);
    let mut lights = Vec::with_capacity(list.len() * 3);

    let mut push_oriented_box = |base: Vec3, rot: Quat, local_c: Vec3, half: Vec3, col: [f32; 4]| {
        let faces: [([Vec3; 4], Vec3); 6] = [
            (
                [
                    Vec3::new(-half.x, half.y, -half.z),
                    Vec3::new(half.x, half.y, -half.z),
                    Vec3::new(half.x, half.y, half.z),
                    Vec3::new(-half.x, half.y, half.z),
                ],
                Vec3::Y,
            ),
            (
                [
                    Vec3::new(-half.x, -half.y, half.z),
                    Vec3::new(half.x, -half.y, half.z),
                    Vec3::new(half.x, -half.y, -half.z),
                    Vec3::new(-half.x, -half.y, -half.z),
                ],
                Vec3::NEG_Y,
            ),
            (
                [
                    Vec3::new(half.x, -half.y, -half.z),
                    Vec3::new(half.x, -half.y, half.z),
                    Vec3::new(half.x, half.y, half.z),
                    Vec3::new(half.x, half.y, -half.z),
                ],
                Vec3::X,
            ),
            (
                [
                    Vec3::new(-half.x, -half.y, half.z),
                    Vec3::new(-half.x, -half.y, -half.z),
                    Vec3::new(-half.x, half.y, -half.z),
                    Vec3::new(-half.x, half.y, half.z),
                ],
                Vec3::NEG_X,
            ),
            (
                [
                    Vec3::new(-half.x, -half.y, -half.z),
                    Vec3::new(half.x, -half.y, -half.z),
                    Vec3::new(half.x, half.y, -half.z),
                    Vec3::new(-half.x, half.y, -half.z),
                ],
                Vec3::NEG_Z,
            ),
            (
                [
                    Vec3::new(half.x, -half.y, half.z),
                    Vec3::new(-half.x, -half.y, half.z),
                    Vec3::new(-half.x, half.y, half.z),
                    Vec3::new(half.x, half.y, half.z),
                ],
                Vec3::Z,
            ),
        ];
        for (corners, n_local) in faces {
            let v0 = verts.len() as u32;
            let n_w = (rot * n_local).normalize_or_zero().to_array();
            for c in corners {
                let p_w = base + rot * (local_c + c);
                verts.push(Vertex {
                    position: p_w.to_array(),
                    normal: n_w,
                    uv: [0.5, 0.5],
                    color: col,
                });
            }
            idxs.extend_from_slice(&[v0, v0 + 1, v0 + 2, v0, v0 + 2, v0 + 3]);
        }
    };

    for ac in list {
        let s = if ac.is_heavy { 1.0 } else { 0.30 };
        let body_col = [0.92, 0.94, 0.97, 1.0];
        let wing_col = [0.76, 0.79, 0.84, 1.0];
        let tail_col = ac.livery_color;
        // Fuselage
        push_oriented_box(ac.position, ac.orientation, Vec3::ZERO, Vec3::new(2.0 * s, 2.1 * s, 18.0 * s), body_col);
        // Main Wings
        push_oriented_box(ac.position, ac.orientation, Vec3::new(0.0, -0.3 * s, 1.5 * s), Vec3::new(17.5 * s, 0.32 * s, 2.8 * s), wing_col);
        // Horizontal Stabilizer
        push_oriented_box(ac.position, ac.orientation, Vec3::new(0.0, 0.5 * s, 16.0 * s), Vec3::new(6.2 * s, 0.22 * s, 1.6 * s), wing_col);
        // Vertical Tailfin (painted in airline/livery color)
        push_oriented_box(ac.position, ac.orientation, Vec3::new(0.0, 4.2 * s, 15.6 * s), Vec3::new(0.28 * s, 3.6 * s, 2.4 * s), tail_col);
        if ac.is_heavy {
            // Twin underwing turbofan nacelles
            push_oriented_box(ac.position, ac.orientation, Vec3::new(-6.2, -1.6, 0.2), Vec3::new(1.1, 1.1, 2.4), tail_col);
            push_oriented_box(ac.position, ac.orientation, Vec3::new(6.2, -1.6, 0.2), Vec3::new(1.1, 1.1, 2.4), tail_col);
        }
        // HDR Wingtip Nav Lights (Port Red, Starboard Green) + Top Red Beacon
        let span = 17.6 * s;
        lights.push((ac.position + ac.orientation * Vec3::new(-span, 0.0, 1.5 * s), 1.4 * s.max(0.5), [1.0, 0.14, 0.12, 1.0]));
        lights.push((ac.position + ac.orientation * Vec3::new(span, 0.0, 1.5 * s), 1.4 * s.max(0.5), [0.14, 1.0, 0.32, 1.0]));
        lights.push((ac.position + ac.orientation * Vec3::new(0.0, 2.4 * s, 0.0), 1.6 * s.max(0.5), [1.0, 0.18, 0.10, 0.9]));
    }
    (verts, idxs, lights)
}

#[cfg(test)]
mod particle_tests {
    use super::*;

    #[test]
    fn traffic_3d_meshes_build_valid_geometry() {
        let list = vec![
            TrafficAircraftInstance {
                position: Vec3::new(100.0, 300.0, -500.0),
                orientation: Quat::IDENTITY,
                is_heavy: true,
                livery_color: [0.12, 0.45, 0.85, 1.0],
            },
            TrafficAircraftInstance {
                position: Vec3::new(-80.0, 120.0, 200.0),
                orientation: Quat::IDENTITY,
                is_heavy: false,
                livery_color: [0.85, 0.22, 0.18, 1.0],
            },
        ];
        let (v, i, lights) = build_traffic_aircraft_geometry(&list);
        assert!(v.len() >= 200 && i.len() >= 300, "expected full 3D aircraft geometry");
        assert_eq!(lights.len(), 6, "expected 3 nav/beacon lights per traffic aircraft");
    }

    #[test]
    fn particle_system_spawn_decay_and_bounds() {
        let mut ps = ParticleSystem::default();
        ps.spawn_touchdown_smoke(Vec3::new(10.0, 0.0, -20.0));
        assert_eq!(ps.items.len(), 8);
        let init_size = ps.items[0].size_m;
        ps.step(0.5);
        assert!(ps.items[0].size_m > init_size, "smoke puffs should expand");
        ps.step(3.0);
        assert!(ps.items.is_empty(), "expired smoke particles should be removed");

        for i in 0..320 {
            ps.spawn_contrail(Vec3::new(0.0, 9000.0, -(i as f32)));
        }
        assert_eq!(ps.items.len(), ParticleSystem::MAX_PARTICLES);
    }

    #[test]
    fn ground_services_3d_meshes_build_valid_geometry() {
        let gs = GroundServiceVisuals {
            aircraft_pos: Vec3::new(0.0, 2.6, 0.0),
            aircraft_rot: Quat::IDENTITY,
            pushback_active: true,
            jetway_ratio: 1.0,
            gpu_active: true,
        };
        let (v, i) = build_ground_services_geometry(&gs);
        assert!(v.len() >= 200 && i.len() >= 300, "expected full 3D pushback tug + jetway + GPU geometry");
    }

    #[test]
    fn alsf2_approach_lights_animate_running_rabbit() {
        let ap = xpl_formats::Airport {
            icao: "KSEA".to_string(),
            name: "Seattle".to_string(),
            elevation_ft: 433.0,
            runways: vec![xpl_formats::Runway {
                width_m: 45.0,
                surface_code: 1,
                end1_name: "16L".to_string(),
                end1_lat: 47.463,
                end1_lon: -122.308,
                end2_name: "34R".to_string(),
                end2_lat: 47.431,
                end2_lon: -122.308,
            }],
            ..Default::default()
        };
        let scene = RunwayScene::from_airport(&ap);
        let mut lines_t0 = Vec::new();
        let mut lines_t1 = Vec::new();
        append_alsf2_approach_lights(&mut lines_t0, &scene, Vec3::new(0.0, 80.0, 900.0), 21.5, 0.05);
        append_alsf2_approach_lights(&mut lines_t1, &scene, Vec3::new(0.0, 80.0, 900.0), 21.5, 0.30);
        assert!(lines_t0.len() > 400, "ALSF-2 must emit full approach lighting bars");
        let strobe_pos = |lines: &[(Vec3, Vec3, [f32; 4])]| {
            lines
                .iter()
                .find(|(_, _, c)| c[0] < 0.95 && c[2] > 0.98)
                .map(|(a, _, _)| *a)
        };
        assert_ne!(
            strobe_pos(&lines_t0),
            strobe_pos(&lines_t1),
            "Running rabbit strobe position must advance with time_sec"
        );
    }

    #[test]
    fn precip_streaks_and_rotor_downwash_particles() {
        let mut lines = Vec::new();
        append_weather_precip_lines(&mut lines, Vec3::new(0.0, 100.0, 0.0), Vec3::NEG_Z, 0.8, 10.0, 1.5);
        assert!(lines.len() >= 100, "Rain should emit 3D world streaks (got {})", lines.len());

        let mut ps = ParticleSystem::default();
        ps.spawn_rotor_downwash(Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(ps.items.len(), 10, "Rotor downwash should spawn 10 expanding dust particles");
    }

    #[test]
    fn night_highway_lights_and_moving_cars_animate() {
        let segs = vec![
            (Vec3::new(820.0, 0.0, -500.0), Vec3::new(820.0, 0.0, 500.0)),
            (Vec3::new(1320.0, 0.0, -500.0), Vec3::new(1320.0, 0.0, 500.0)),
        ];
        let mut l0 = Vec::new();
        let mut l1 = Vec::new();
        append_highway_lights_for_segments(&mut l0, &segs, Vec3::ZERO, 21.5, 0.0);
        append_highway_lights_for_segments(&mut l1, &segs, Vec3::ZERO, 21.5, 1.5);
        assert!(l0.len() >= 20, "Highway segments should emit streetlights & cars");
        assert_ne!(l0.last().unwrap().0, l1.last().unwrap().0, "Highway cars must move with time_sec");
    }

    #[test]
    fn seaplane_water_spray_particles_spawn() {
        let mut ps = ParticleSystem::default();
        ps.spawn_water_spray(Vec3::new(0.0, 0.0, 0.0), Vec3::NEG_Z, 28.0);
        assert_eq!(ps.items.len(), 6, "Seaplane water spray should emit 6 twin wake particles");
    }

    #[test]
    fn carrier_iflols_and_fire_steam_particles() {
        let mut lines = Vec::new();
        append_carrier_deck_and_iflols_lights(
            &mut lines,
            CARRIER_DECK_POS + Vec3::new(0.0, 35.0, 450.0),
            21.4,
        );
        assert!(lines.len() >= 120, "Carrier IFLOLS & deck lighting must emit full light array");

        let mut ps = ParticleSystem::default();
        ps.spawn_engine_fire_plume(Vec3::new(-12.0, 50.0, 0.0), Vec3::new(0.0, 0.0, -80.0));
        assert_eq!(ps.items.len(), 4);
        ps.spawn_catapult_steam(CARRIER_DECK_POS);
        assert_eq!(ps.items.len(), 9);
    }

    #[test]
    fn airport_beacon_beams_and_obstruction_strobes_rotate() {
        let ap = xpl_formats::Airport {
            icao: "KSEA".to_string(),
            name: "Seattle".to_string(),
            elevation_ft: 433.0,
            ..Default::default()
        };
        let scene = RunwayScene::from_airport(&ap);
        let mut l0 = Vec::new();
        let mut l1 = Vec::new();
        append_airport_beacon_and_obstruction_lights(&mut l0, &scene, 21.5, 0.2);
        append_airport_beacon_and_obstruction_lights(&mut l1, &scene, 21.5, 1.4);
        assert!(l0.len() >= 10, "Beacon must emit green & white rotating beams");
        assert_ne!(l0[0].1, l1[0].1, "Airport beacon beams must rotate over time_sec");
    }

    #[test]
    fn glider_tow_rope_catenary_sag() {
        let mut lines = Vec::new();
        append_glider_tow_rope(&mut lines, Vec3::new(0.0, 120.0, 0.0), Vec3::new(0.0, 0.0, -300.0));
        assert_eq!(lines.len(), 18);
        // Midpoint of catenary rope must sag below straight chord midpoint (60m)
        assert!(lines[8].1.y < 59.0, "Glider tow rope midpoint should exhibit realistic catenary sag");
    }

    #[test]
    fn wildfire_and_water_bomb_drop_particles() {
        let mut ps = ParticleSystem::default();
        ps.spawn_wildfire(Vec3::new(200.0, 10.0, -300.0));
        assert_eq!(ps.items.len(), 6);
        ps.spawn_water_bomb_drop(Vec3::new(200.0, 40.0, -300.0), Vec3::new(0.0, 0.0, -50.0));
        assert_eq!(ps.items.len(), 12);
    }

    #[test]
    fn ambient_balloons_and_ferry_build_valid_geometry() {
        let actors = vec![
            AmbientWorldActor {
                kind: AmbientWorldActorKind::HotAirBalloon,
                position: Vec3::new(300.0, 180.0, -400.0),
                yaw_rad: 0.4,
                primary_color: [0.92, 0.22, 0.18, 1.0],
            },
            AmbientWorldActor {
                kind: AmbientWorldActorKind::FerryShip,
                position: Vec3::new(-4200.0, -130.0, -400.0),
                yaw_rad: 0.0,
                primary_color: [0.10, 0.52, 0.28, 1.0],
            },
        ];
        let (v, i) = build_ambient_actors_geometry(&actors);
        assert!(v.len() >= 200 && i.len() >= 300, "expected full 3D balloon + ferry geometry");
    }

    #[test]
    fn oil_rig_helipad_mesh_and_deck_collision() {
        let mut v = Vec::new();
        let mut i = Vec::new();
        append_oil_rig_mesh(&mut v, &mut i, OIL_RIG_POS);
        assert!(v.len() >= 200 && i.len() >= 300, "Oil rig must build full 3D mesh");
        assert!(oil_rig_deck_y_at(OIL_RIG_POS.x + 22.0, OIL_RIG_POS.z).is_some());
        assert!(oil_rig_deck_y_at(0.0, 0.0).is_none());
    }

    #[test]
    fn reentry_plasma_particles_spawn() {
        let mut ps = ParticleSystem::default();
        ps.spawn_reentry_plasma(Vec3::new(0.0, 22_000.0, 0.0), Vec3::NEG_Z);
        assert_eq!(ps.items.len(), 5);
    }

    #[test]
    fn bird_flock_and_jet_exhaust_particles() {
        let mut v = Vec::new();
        let mut i = Vec::new();
        append_bird_flock_mesh(&mut v, &mut i, Vec3::new(0.0, 80.0, -200.0), 1.5, 12);
        assert_eq!(v.len(), 48);
        assert_eq!(i.len(), 144);
        let mut ps = ParticleSystem::default();
        ps.spawn_jet_exhaust_smoke(Vec3::new(0.0, 200.0, 0.0), Vec3::NEG_Z);
        assert_eq!(ps.items.len(), 1);
    }

    #[test]
    fn frigate_helideck_and_vtol_mach_cone_geometry() {
        let mut v = Vec::new();
        let mut i = Vec::new();
        append_frigate_mesh(&mut v, &mut i, FRIGATE_POS);
        assert!(v.len() >= 200 && i.len() >= 300);
        assert!(frigate_deck_y_at(FRIGATE_POS.x, FRIGATE_POS.z + 36.0).is_some());
        assert!(frigate_deck_y_at(0.0, 0.0).is_none());

        let mut cv = Vec::new();
        let mut ci = Vec::new();
        append_mach_vapor_cone_mesh(&mut cv, &mut ci, Vec3::ZERO, 0.0);
        assert!(cv.len() >= 28 && ci.len() >= 150);

        let mut ps = ParticleSystem::default();
        ps.spawn_vtol_hover_plume(Vec3::ZERO, Vec3::NEG_Y);
        ps.spawn_jato_rocket_smoke(Vec3::ZERO, Vec3::NEG_Z);
        assert_eq!(ps.items.len(), 6);
    }

    #[test]
    fn xp11_ui_theme_and_water_altitude_helpers() {
        assert!(classify_water_vertex([0.14, 0.36, 0.62, 1.0], 1.0));
        assert!(!classify_water_vertex([0.72, 0.92, 0.64, 1.0], 1.0));
        assert!(!classify_water_vertex([0.14, 0.36, 0.62, 1.0], 0.2));
    }

    #[test]
    fn srgb_and_non_srgb_view_format_mapping() {
        assert_eq!(non_srgb_ui_format(wgpu::TextureFormat::Rgba8UnormSrgb), wgpu::TextureFormat::Rgba8Unorm);
        assert_eq!(non_srgb_ui_format(wgpu::TextureFormat::Bgra8UnormSrgb), wgpu::TextureFormat::Bgra8Unorm);
    }

    #[test]
    fn coastal_shoreline_and_golden_hour_math() {
        let shore_t = ((-130.0f32 - (-124.0)) / (-131.5 - (-124.0))).clamp(0.0, 1.0);
        assert!(shore_t > 0.7 && shore_t < 0.9);
        let twilight = (1.0f32 - (0.12f32 - 0.11).abs() * 4.2).clamp(0.0, 1.0);
        assert!(twilight > 0.9);
    }

    #[test]
    fn valley_mist_altitude_attenuation_check() {
        let low = (-((-100.0f32 + 115.0).max(0.0) * 0.0085)).exp();
        let high = (-((800.0f32 + 115.0).max(0.0) * 0.0085)).exp();
        assert!(low > 0.8 && high < 0.01, "Valley mist must hug lowlands and clear on peaks");
    }

    #[test]
    fn x15_rocket_mach_diamonds_particles() {
        let mut ps = ParticleSystem::default();
        ps.spawn_rocket_mach_diamonds(Vec3::new(0.0, 42_000.0, 0.0), Vec3::NEG_Z);
        assert_eq!(ps.items.len(), 6);
    }

    #[test]
    fn flight_path_ribbon_builds_valid_3d_segments() {
        let samples = vec![
            (Vec3::new(0.0, 100.0, 0.0), Vec3::new(6.0, 0.0, 0.0)),
            (Vec3::new(0.0, 110.0, -50.0), Vec3::new(5.5, 2.0, 0.0)),
            (Vec3::new(5.0, 125.0, -100.0), Vec3::new(5.0, 3.0, 0.0)),
        ];
        let mut lines = Vec::new();
        append_flight_path_ribbon(&mut lines, &samples);
        assert_eq!(lines.len(), 8);
    }

    #[test]
    fn ils_3d_approach_gates_follow_3deg_glideslope() {
        let mut lines = Vec::new();
        append_ils_approach_gates(&mut lines, Vec3::ZERO, Vec3::NEG_Z, 6);
        assert_eq!(lines.len(), 30, "6 gates * 5 segments each");
        // Gate 6 must be higher than Gate 1 along the 3° glideslope
        assert!(lines[25].0.y > lines[0].0.y + 45.0);
    }

    #[test]
    fn blade_element_3d_force_vectors_span_wings() {
        let mut lines = Vec::new();
        append_blade_element_force_vectors(&mut lines, Vec3::ZERO, Quat::IDENTITY, 15.0, 1.2, 1.0);
        // 1 spar + 20 lift + 20 drag + 4 tail = 45 segments
        assert_eq!(lines.len(), 45);
        // Wing spar spans full 15 m
        assert!((lines[0].1.x - lines[0].0.x - 15.0).abs() < 1e-3);
        // Lift vectors point upward (+Y)
        assert!(lines[1].1.y > lines[1].0.y + 1.0);
    }

    #[test]
    fn wingtip_vortex_spirals_counter_rotate_and_sink() {
        let mut lines = Vec::new();
        append_wingtip_vortex_spirals(&mut lines, Vec3::ZERO, Quat::IDENTITY, 12.0, 48.0, 0.0);
        // 2 wingtips * 36 segments = 72 segments
        assert_eq!(lines.len(), 72);
        // Trail extends aft (+Z) and sinks under downwash (-Y)
        assert!(lines[35].1.z > 40.0);
        assert!(lines[35].1.y < -1.5);
    }

    #[test]
    fn lightning_bolt_3d_reaches_ground_with_branches() {
        let mut lines = Vec::new();
        append_lightning_bolt_3d(&mut lines, Vec3::new(0.0, 1200.0, -800.0), 0.0, 42);
        // 14 core + 14 halo + 3 branches * 3 = 37 segments
        assert_eq!(lines.len(), 37);
        let min_y = lines.iter().map(|l| l.1.y).fold(f32::INFINITY, f32::min);
        assert!(min_y <= 0.1, "Lightning bolt must reach ground_y (got {min_y})");
    }

    #[test]
    fn thermal_updraft_column_3d_rises_to_cloud_base() {
        let mut lines = Vec::new();
        append_thermal_updraft_column_3d(&mut lines, Vec3::new(0.0, 50.0, 0.0), 400.0, 35.0, 0.25);
        // 6 rings * 18 + 2 spirals * 28 = 164 segments
        assert_eq!(lines.len(), 164);
        let max_y = lines.iter().map(|l| l.1.y).fold(f32::NEG_INFINITY, f32::max);
        assert!(max_y >= 449.0, "Thermal updraft must reach cloud base (got {max_y})");
    }

    #[test]
    fn cockpit_inn_out_visibility_rule_1to1() {
        let inn = Obj8Visibility::from_filename("Jetranger_cockpit_INN.obj");
        let out = Obj8Visibility::from_filename("Jetranger_cockpit_OUT.obj");
        let std = Obj8Visibility::from_filename("Cessna_172SP_cockpit.obj");
        assert_eq!(inn, Obj8Visibility::InteriorOnly);
        assert_eq!(out, Obj8Visibility::ExteriorOnly);
        assert_eq!(std, Obj8Visibility::Always);
        // Inside 3D cockpit (is_external = false): INN visible, OUT (pilot head) hidden!
        assert!(inn.is_visible(false) && !out.is_visible(false) && std.is_visible(false));
        // Outside Chase/Orbit (is_external = true): OUT (3D pilot) visible, INN hidden!
        assert!(!inn.is_visible(true) && out.is_visible(true) && std.is_visible(true));
    }

    #[test]
    fn blade_element_flight_model_vectors_3d_1to1() {
        let acf_path = std::path::Path::new(
            "/Users/lakomoor/ported/XPL/X-Plane 10/Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf",
        );
        if !acf_path.is_file() {
            return;
        }
        let acf = xpl_formats::AcfAircraft::from_file(acf_path).expect("parse C172 .acf");
        let mut dr = DataRefStore::new();
        dr.set("sim/flightmodel/position/indicated_airspeed", 105.0);
        dr.set("sim/flightmodel/position/alpha", 4.5);
        dr.set("sim/cockpit2/engine/actuators/throttle_ratio[0]", 0.80);
        let mut lines = Vec::new();
        append_flight_model_vectors_3d(&mut lines, &acf, Vec3::ZERO, Quat::IDENTITY, &dr);
        let green = lines.iter().filter(|l| l.2[1] > 0.9 && l.2[0] < 0.3).count();
        let red = lines.iter().filter(|l| l.2[0] > 0.9 && l.2[1] < 0.35).count();
        let cyan = lines.iter().filter(|l| l.2[2] > 0.9 && l.2[1] > 0.8).count();
        assert!(green > 20, "must emit green blade-element lift vectors (got {green})");
        assert!(red > 20, "must emit red blade-element drag vectors (got {red})");
        assert!(cyan >= 7, "must emit cyan engine thrust vector arrow (got {cyan})");
    }
}
