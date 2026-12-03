use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xpl_dataref::DataRefStore;
use xpl_formats::{AcfAircraft, AcfPanelInstrument};

#[derive(Clone)]
struct SpriteImage {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

impl SpriteImage {
    fn load(path: &Path) -> Option<Self> {
        let img = image::open(path).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Some(Self {
            w,
            h,
            rgba: img.into_raw(),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnimRole {
    Static,
    Airspeed,
    Attitude,
    Altimeter,
    Vsi,
    Heading,
    TurnCoord,
    Rpm,
    VorObs,
    RadioNavCom1,
    RadioNavCom2,
    RadioXpdr,
    EfisHorizon,
    EfisHsi,
    EfisAirspeed,
    EfisAltitude,
}

struct PlacedInstrument {
    cx: f32,
    cy: f32,
    scale: f32,
    role: AnimRole,
    base: Option<SpriteImage>,
    l1: Option<SpriteImage>,
    l2: Option<SpriteImage>,
    l3: Option<SpriteImage>,
    l4: Option<SpriteImage>,
}

/// 1:1 X-Plane 10 Cockpit Panel Compositor.
///
/// Parses the aircraft's exact `PANEL_3D_BEGIN` / `PANEL_2D_BEGIN` layout from `.acf`,
/// resolves real X-Plane 10 instrument PNG sprite layers (`base.png`, `-1.png`..`-4.png`)
/// from `<xplane_dir>/Resources/bitmaps/cockpit/` with `<aircraft_dir>/cockpit/` and
/// `<aircraft_dir>/cockpit_3d/` overrides, composites all static layers onto `Panel.png`,
/// and animates live flight instruments from `DataRefStore` every frame.
pub struct DynamicCockpitPanel {
    width: u32,
    height: u32,
    base_rgba: Vec<u8>,
    frame_rgba: Vec<u8>,
    animated: Vec<PlacedInstrument>,
    texture: wgpu::Texture,
    pub bind_group: Arc<wgpu::BindGroup>,
}

impl DynamicCockpitPanel {
    pub fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        acf: &AcfAircraft,
        aircraft_dir: &Path,
        xplane_dir: &Path,
    ) -> Option<Self> {
        let panel_path = [
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel.png"),
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel_General.png"),
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel_Airliner.png"),
            aircraft_dir.join("cockpit/-PANELS-/Panel_General.png"),
            aircraft_dir.join("cockpit/-PANELS-/Panel_Airliner.png"),
            aircraft_dir.join("cockpit/-PANELS-/Panel.png"),
            aircraft_dir.join("cockpit/-PANELS-/panel.png"),
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel_Preview.png"),
        ]
        .into_iter()
        .find(|p| p.is_file())?;

        let img = image::open(&panel_path).ok()?.to_rgba8();
        let (width, height) = img.dimensions();
        let mut base_rgba = img.into_raw();

        // Build case-insensitive sprite catalog with exact X-Plane 10 override priority:
        // 1) Resources/bitmaps/cockpit/  2) <aircraft>/cockpit/  3) <aircraft>/cockpit_3d/
        let mut catalog: HashMap<String, PathBuf> = HashMap::new();
        index_pngs_recursive(&xplane_dir.join("Resources/bitmaps/cockpit"), &mut catalog);
        index_pngs_recursive(&aircraft_dir.join("cockpit"), &mut catalog);
        index_pngs_recursive(&aircraft_dir.join("cockpit_3d"), &mut catalog);

        let mut sprite_cache: HashMap<PathBuf, SpriteImage> = HashMap::new();
        let mut animated = Vec::new();
        let mut resolved_count = 0usize;

        for inst in &acf.panel_instruments {
            let cx = inst.pos_x;
            let cy = if acf.panel_uses_3d_origin {
                (height as f32 - 256.0) - inst.pos_y
            } else {
                height as f32 - inst.pos_y
            };
            if cx < -128.0
                || cx > width as f32 + 128.0
                || cy < -128.0
                || cy > height as f32 + 128.0
            {
                continue;
            }

            if is_skipped_generic_sheet(inst) {
                continue;
            }

            let Some(stem) = resolve_sprite_stem(&catalog, inst) else {
                continue;
            };
            resolved_count += 1;

            let role = classify_instrument(&inst.kind, &stem);
            let is_card_role = matches!(
                role,
                AnimRole::Attitude | AnimRole::EfisHorizon | AnimRole::Heading | AnimRole::EfisHsi
            );

            let base = load_layer(&catalog, &mut sprite_cache, &stem)
                .filter(|img| !is_font_strip(img, None, false));
            let l1 = load_layer(&catalog, &mut sprite_cache, &format!("{stem}-1"))
                .filter(|img| !is_font_strip(img, base.as_ref(), is_card_role));
            let l2 = load_layer(&catalog, &mut sprite_cache, &format!("{stem}-2"))
                .filter(|img| !is_font_strip(img, base.as_ref(), is_card_role));
            let l3 = load_layer(&catalog, &mut sprite_cache, &format!("{stem}-3"))
                .filter(|img| !is_font_strip(img, base.as_ref(), is_card_role));
            // In X-Plane 10, -4.png on radios, engine gauges, clocks, and EFIS digital displays
            // is a glyph/digit font strip (`0123456789...`), never a direct visual overlay.
            let skip_l4 = stem.starts_with("rad_")
                || stem.starts_with("engine_")
                || stem.starts_with("multi_")
                || stem.starts_with("clock_")
                || stem.starts_with("ann_")
                || stem.starts_with("garmin_")
                || (stem.starts_with("el_") && !matches!(role, AnimRole::EfisHorizon | AnimRole::EfisHsi));
            let l4 = if skip_l4 {
                None
            } else {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-4"))
                    .filter(|img| !is_font_strip(img, base.as_ref(), false))
            };

            // Always bake the static base plate into base_rgba once
            if let Some(ref b) = base {
                blit_sprite(
                    &mut base_rgba,
                    width,
                    height,
                    b,
                    cx,
                    cy,
                    inst.size,
                    0.0,
                    0.0,
                    0.0,
                    None,
                );
            }

            if role == AnimRole::Static {
                // Bake non-font static sub-layers once so per-frame cost is zero
                for layer in [&l1, &l2, &l3, &l4].into_iter().flatten() {
                    blit_sprite(
                        &mut base_rgba,
                        width,
                        height,
                        layer,
                        cx,
                        cy,
                        inst.size,
                        0.0,
                        0.0,
                        0.0,
                        None,
                    );
                }
            } else {
                animated.push(PlacedInstrument {
                    cx,
                    cy,
                    scale: inst.size,
                    role,
                    base,
                    l1,
                    l2,
                    l3,
                    l4,
                });
            }
        }

        let frame_rgba = base_rgba.clone();

        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dynamic_cockpit_panel"),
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
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &frame_rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = Arc::new(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("dynamic_cockpit_panel_bg"),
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
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        }));

        log::info!(
            "Loaded 1:1 X-Plane cockpit panel {:?} ({}x{}, {}/{} instruments resolved, {} animated)",
            panel_path.file_name().unwrap_or_default(),
            width,
            height,
            resolved_count,
            acf.panel_instruments.len(),
            animated.len()
        );

        Some(Self {
            width,
            height,
            base_rgba,
            frame_rgba,
            animated,
            texture,
            bind_group,
        })
    }

    /// Composite live animated instrument layers from `DataRefStore` onto `Panel.png` and upload.
    pub fn update(&mut self, queue: &wgpu::Queue, dr: &DataRefStore) {
        self.frame_rgba.copy_from_slice(&self.base_rgba);

        let ias = dr.get("sim/flightmodel/position/indicated_airspeed");
        let pitch_deg = dr.get("sim/flightmodel/position/theta");
        let roll_deg = dr.get("sim/flightmodel/position/phi");
        let hdg_deg = dr.get("sim/flightmodel/position/psi");
        let rpm = dr.get("sim/flightmodel/engine/POINT_tacrad[0]") * 60.0 / std::f32::consts::TAU;
        let vsi_fpm = dr.get("sim/cockpit2/gauges/indicators/vvi_fpm_pilot");
        let alt_ft = dr.get("sim/cockpit2/gauges/indicators/altitude_ft_pilot");
        let nav1_hdef = dr.get("sim/cockpit/radios/nav1_hdef_dot");

        let w = self.width;
        let h = self.height;

        for inst in &self.animated {
            let clip_r = inst
                .base
                .as_ref()
                .map(|b| b.w.min(b.h) as f32 * 0.45 * inst.scale)
                .unwrap_or(52.0 * inst.scale);

            match inst.role {
                AnimRole::Airspeed => {
                    // Calibrated ASI sweep (0..180 kt -> 0..320 deg)
                    let ang = ((ias / 180.0).clamp(0.0, 1.0) * 320.0).to_radians();
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, ang, 0.0, 0.0, None);
                    } else {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.82, ang - std::f32::consts::FRAC_PI_2, [245, 245, 245, 255]);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Attitude | AnimRole::EfisHorizon => {
                    let bank_rad = -roll_deg.to_radians();
                    let pitch_px = (pitch_deg.clamp(-30.0, 30.0)) * 2.2 * inst.scale;
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.90));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, pitch_px, clip);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, 0.0, clip);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Altimeter => {
                    let ang_100 = ((alt_ft % 1000.0) / 1000.0 * 360.0).to_radians();
                    let ang_1k = ((alt_ft % 10_000.0) / 10_000.0 * 360.0).to_radians();
                    let mut drew_sprite = false;
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, ang_1k, 0.0, 0.0, None);
                        drew_sprite = true;
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, ang_100, 0.0, 0.0, None);
                        drew_sprite = true;
                    }
                    if !drew_sprite {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.56, ang_1k - std::f32::consts::FRAC_PI_2, [230, 230, 230, 255]);
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.84, ang_100 - std::f32::consts::FRAC_PI_2, [255, 255, 255, 255]);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Vsi => {
                    let ang = ((vsi_fpm / 2000.0).clamp(-1.0, 1.0) * 165.0 - 90.0).to_radians();
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, ang + std::f32::consts::FRAC_PI_2, 0.0, 0.0, None);
                    } else {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.80, ang, [245, 245, 245, 255]);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Heading | AnimRole::EfisHsi => {
                    let card_rad = -hdg_deg.to_radians();
                    let clip = Some((inst.cx, inst.cy, clip_r));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, card_rad, 0.0, 0.0, clip);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                    if inst.role == AnimRole::EfisHsi {
                        let hdg_str = format!("{:03}", ((hdg_deg.rem_euclid(360.0)).round() as i32) % 360);
                        draw_text_5x7(
                            &mut self.frame_rgba,
                            w,
                            h,
                            (inst.cx - 12.0 * inst.scale) as i32,
                            (inst.cy - clip_r * 0.92) as i32,
                            &hdg_str,
                            1,
                            [60, 255, 110, 255],
                        );
                    }
                }
                AnimRole::TurnCoord => {
                    let bank_rad = (roll_deg.clamp(-35.0, 35.0) * 0.65).to_radians();
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, 0.0, None);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Rpm => {
                    let ang = ((rpm / 3000.0).clamp(0.0, 1.0) * 240.0 - 210.0).to_radians();
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, ang + std::f32::consts::FRAC_PI_2, 0.0, 0.0, None);
                    } else if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, ang + std::f32::consts::FRAC_PI_2, 0.0, 0.0, None);
                    } else {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.78, ang, [245, 245, 245, 255]);
                    }
                }
                AnimRole::VorObs => {
                    let cdi_px = nav1_hdef.clamp(-2.5, 2.5) * 9.0 * inst.scale;
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.88));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, clip);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, cdi_px, 0.0, clip);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::RadioNavCom1 => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(200.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(50.0);
                    let tx = (inst.cx - bw * 0.44) as i32;
                    let ty = (inst.cy - bh * 0.30) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, "119.90 121.90  116.80 110.50", 1, [255, 130, 35, 255]);
                }
                AnimRole::RadioNavCom2 => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(200.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(50.0);
                    let tx = (inst.cx - bw * 0.44) as i32;
                    let ty = (inst.cy - bh * 0.30) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, "120.40 118.00  113.40 109.70", 1, [255, 130, 35, 255]);
                }
                AnimRole::RadioXpdr => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(180.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(40.0);
                    let tx = (inst.cx + bw * 0.05) as i32;
                    let ty = (inst.cy - bh * 0.22) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, "1200 ALT", 1, [255, 145, 45, 255]);
                }
                AnimRole::EfisAirspeed => {
                    let ias_str = format!("{:03}", ias.max(0.0).round() as i32);
                    draw_text_5x7(
                        &mut self.frame_rgba,
                        w,
                        h,
                        (inst.cx - 12.0 * inst.scale) as i32,
                        (inst.cy - 4.0) as i32,
                        &ias_str,
                        1,
                        [240, 255, 240, 255],
                    );
                }
                AnimRole::EfisAltitude => {
                    let alt_str = format!("{:05}", alt_ft.max(0.0).round() as i32);
                    draw_text_5x7(
                        &mut self.frame_rgba,
                        w,
                        h,
                        (inst.cx - 18.0 * inst.scale) as i32,
                        (inst.cy - 4.0) as i32,
                        &alt_str,
                        1,
                        [240, 255, 240, 255],
                    );
                }
                AnimRole::Static => {}
            }
        }

        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.frame_rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * self.width),
                rows_per_image: Some(self.height),
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

fn index_pngs_recursive(dir: &Path, map: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            // Skip -PANELS- background directory so it doesn't shadow instrument names
            if p.file_name().and_then(|s| s.to_str()) == Some("-PANELS-") {
                continue;
            }
            index_pngs_recursive(&p, map);
        } else if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false) {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                map.insert(stem.to_ascii_lowercase(), p);
            }
        }
    }
}

fn is_skipped_generic_sheet(inst: &AcfPanelInstrument) -> bool {
    let k = inst.kind.to_ascii_lowercase();
    let img = inst.image.to_ascii_lowercase();
    // Skip raw X-Plane font/glyph sprite sheets and multi-frame generic digit strips
    // (`gen_LED`, `gen_text`, `gen_rolling`, `NumVerde`, `EFIS_*` text-only strips).
    matches!(
        k.as_str(),
        "gen_led"
            | "gen_text"
            | "gen_rolling"
            | "gen_annun"
            | "efis_baro"
            | "efis_machnumber"
            | "efis_decision_height"
            | "efis_radio_alt"
            | "efis_tas"
            | "efis_gs"
            | "efis_tat"
            | "efis_sat"
            | "efis_wind"
            | "efis_clock"
    ) || k.starts_with("dig_")
        || k.starts_with("ann_")
        || img.contains("num")
        || img.contains("font")
        || img.contains("led")
}

fn is_font_strip(img: &SpriteImage, base: Option<&SpriteImage>, allow_large_card: bool) -> bool {
    // Horizontal glyph/digit sheet like `0123456789...` (very wide and short)
    if img.w > img.h.saturating_mul(4) && img.h <= 48 {
        return true;
    }
    // Multi-frame animation sheet or oversized digit sheet relative to the base faceplate
    if !allow_large_card {
        if let Some(b) = base {
            if img.w > b.w.saturating_mul(2) || img.h > b.h.saturating_mul(2) {
                return true;
            }
        }
    }
    false
}

fn resolve_sprite_stem(catalog: &HashMap<String, PathBuf>, inst: &AcfPanelInstrument) -> Option<String> {
    let mut candidates: Vec<String> = Vec::with_capacity(10);
    if !inst.image.is_empty() {
        candidates.push(inst.image.trim_end_matches(".png").to_ascii_lowercase());
    }
    let name_clean = inst.name.trim_end_matches(".png").to_ascii_lowercase();
    let kind_clean = inst.kind.trim_end_matches(".png").to_ascii_lowercase();
    candidates.push(name_clean.clone());
    candidates.push(kind_clean.clone());

    // Exact X-Plane 10 standard instrument kind -> stock bitmap stem aliases
    let alias = match kind_clean.as_str() {
        "asi_ga" | "asi_adap_ga" | "ins_asi" => Some("asi_adap_ga"),
        "horiz_vac_adj" | "horizon_vac_ga" | "ins_horizon" => Some("horizon_ga_vac_adj"),
        "alt_ga" | "ins_alt" => Some("alt_ga"),
        "vvi2k_ga" | "vvi_ga" => Some("vvi_2000_ga"),
        "ins_dg" | "dg_ga" => Some("dg"),
        "ins_turn" | "turn_ga" => Some("turn_slip_ga"),
        "ins_vor1_obs" => Some("vor_1_obs"),
        "ins_vor2_obs" => Some("vor_2_obs"),
        "ins_adf_conven1_ga" => Some("adf_1_ga"),
        "eng_rnd_prp" => Some("engine_rpm_prop"),
        "eng_rnd_ff" => Some("engine_ff"),
        "eng_rnd_egt" => Some("engine_egt"),
        "eng_rnd_oilt" => Some("engine_oilt"),
        "eng_rnd_oilp" => Some("engine_oilp"),
        "ins_fuel_round_twin_ga" => Some("fuel_round_twin_ga"),
        "efis_horizon" => Some("el_horizon"),
        "efis_airspeed" => Some("el_airspeed"),
        "efis_altitude" => Some("el_altitude"),
        "efis_vvi_vert" => Some("el_vvi_vert"),
        "efis_hsi_semi_circle" => Some("el_hsi_semi_circle"),
        "efis_flap" => Some("el_flap"),
        "efis_gear" => Some("el_gear"),
        "efis_glideslope" => Some("el_glideslope"),
        _ => None,
    };
    if let Some(a) = alias {
        candidates.push(a.to_string());
    }
    if let Some(rest) = kind_clean.strip_prefix("efis_") {
        candidates.push(format!("el_{rest}"));
    }
    if let Some(rest) = kind_clean.strip_prefix("ins_") {
        candidates.push(rest.to_string());
    }

    for cand in candidates {
        if catalog.contains_key(&cand) || catalog.contains_key(&format!("{cand}-1")) {
            return Some(cand);
        }
    }
    None
}

fn load_layer(
    catalog: &HashMap<String, PathBuf>,
    cache: &mut HashMap<PathBuf, SpriteImage>,
    stem: &str,
) -> Option<SpriteImage> {
    let path = catalog.get(stem)?;
    if let Some(img) = cache.get(path) {
        return Some(img.clone());
    }
    let img = SpriteImage::load(path)?;
    cache.insert(path.clone(), img.clone());
    Some(img)
}

fn classify_instrument(kind: &str, stem: &str) -> AnimRole {
    let k = kind.to_ascii_lowercase();
    let s = stem.to_ascii_lowercase();
    if k.contains("efis_horizon") || s == "el_horizon" {
        AnimRole::EfisHorizon
    } else if k.contains("efis_hsi") || s.contains("el_hsi") {
        AnimRole::EfisHsi
    } else if k == "efis_airspeed" || s == "el_airspeed" {
        AnimRole::EfisAirspeed
    } else if k == "efis_altitude" || s == "el_altitude" {
        AnimRole::EfisAltitude
    } else if s.contains("navcom1") || k.contains("navcom1") {
        AnimRole::RadioNavCom1
    } else if s.contains("navcom2") || k.contains("navcom2") {
        AnimRole::RadioNavCom2
    } else if s.contains("transponder") || k.contains("transponder") {
        AnimRole::RadioXpdr
    } else if k.contains("asi") || s.starts_with("asi_") {
        AnimRole::Airspeed
    } else if k.contains("horiz") || s.contains("horizon") {
        AnimRole::Attitude
    } else if k.starts_with("alt_") || s.starts_with("alt_") {
        AnimRole::Altimeter
    } else if k.contains("vvi") || s.contains("vvi") {
        AnimRole::Vsi
    } else if k == "ins_dg" || s == "dg" || k.contains("hsi") {
        AnimRole::Heading
    } else if k.contains("turn") || s.contains("turn_slip") {
        AnimRole::TurnCoord
    } else if k.contains("rpm") || k == "eng_rnd_prp" {
        AnimRole::Rpm
    } else if k.contains("vor") {
        AnimRole::VorObs
    } else {
        AnimRole::Static
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_sprite(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    src: &SpriteImage,
    cx: f32,
    cy: f32,
    scale: f32,
    rot_rad: f32,
    off_x: f32,
    off_y: f32,
    clip_circle: Option<(f32, f32, f32)>,
) {
    let sw = src.w as f32;
    let sh = src.h as f32;
    let half_w = sw * 0.5 * scale;
    let half_h = sh * 0.5 * scale;
    let radius = (half_w * half_w + half_h * half_h).sqrt().ceil() as i32 + 1;
    let x0 = ((cx + off_x) as i32 - radius).max(0);
    let x1 = ((cx + off_x) as i32 + radius).min(dst_w as i32 - 1);
    let y0 = ((cy + off_y) as i32 - radius).max(0);
    let y1 = ((cy + off_y) as i32 + radius).min(dst_h as i32 - 1);

    let (sin_r, cos_r) = (-rot_rad).sin_cos();
    let inv_scale = 1.0 / scale.max(0.05);
    let scx = sw * 0.5;
    let scy = sh * 0.5;

    for py in y0..=y1 {
        let dy_clip = py as f32 - cy;
        for px in x0..=x1 {
            if let Some((ccx, ccy, cr)) = clip_circle {
                let dx_c = px as f32 - ccx;
                let dy_c = py as f32 - ccy;
                if dx_c * dx_c + dy_c * dy_c > cr * cr {
                    continue;
                }
            }
            let _ = dy_clip;
            let dx = (px as f32 - (cx + off_x)) * inv_scale;
            let dy = (py as f32 - (cy + off_y)) * inv_scale;
            let sx = (dx * cos_r - dy * sin_r + scx).round() as i32;
            let sy = (dx * sin_r + dy * cos_r + scy).round() as i32;
            if sx < 0 || sx >= src.w as i32 || sy < 0 || sy >= src.h as i32 {
                continue;
            }
            let si = ((sy as u32 * src.w + sx as u32) * 4) as usize;
            let a = src.rgba[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let di = ((py as u32 * dst_w + px as u32) * 4) as usize;
            if a == 255 {
                dst[di..di + 4].copy_from_slice(&src.rgba[si..si + 4]);
            } else {
                let inv_a = 255 - a;
                dst[di] = ((src.rgba[si] as u32 * a + dst[di] as u32 * inv_a) / 255) as u8;
                dst[di + 1] = ((src.rgba[si + 1] as u32 * a + dst[di + 1] as u32 * inv_a) / 255) as u8;
                dst[di + 2] = ((src.rgba[si + 2] as u32 * a + dst[di + 2] as u32 * inv_a) / 255) as u8;
                dst[di + 3] = 255;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_needle(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    cx: f32,
    cy: f32,
    len: f32,
    angle_rad: f32,
    col: [u8; 4],
) {
    let steps = (len as i32).max(8);
    let (sa, ca) = angle_rad.sin_cos();
    for s in 0..=steps {
        let r = s as f32;
        let x = (cx + ca * r).round() as i32;
        let y = (cy + sa * r).round() as i32;
        for oy in -1..=1 {
            for ox in -1..=1 {
                let px = x + ox;
                let py = y + oy;
                if px >= 0 && px < dst_w as i32 && py >= 0 && py < dst_h as i32 {
                    let i = ((py as u32 * dst_w + px as u32) * 4) as usize;
                    dst[i..i + 4].copy_from_slice(&col);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_5x7(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    x: i32,
    y: i32,
    text: &str,
    scale: i32,
    col: [u8; 4],
) {
    let mut cx = x;
    for ch in text.chars() {
        let rows: [u8; 7] = match ch {
            '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
            '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
            '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
            '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
            '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
            '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
            '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
            '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
            '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
            '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
            'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
            'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
            _ => [0; 7],
        };
        for (ry, bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y + ry as i32 * scale + sy;
                            if px >= 0 && px < dst_w as i32 && py >= 0 && py < dst_h as i32 {
                                let i = ((py as u32 * dst_w + px as u32) * 4) as usize;
                                dst[i..i + 4].copy_from_slice(&col);
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}
