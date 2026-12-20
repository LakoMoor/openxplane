use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use xpl_dataref::DataRefStore;
use xpl_formats::{AcfAircraft, AcfPanelInstrument, CustomGaugeLimit, PanelShowCondition};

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

    /// Slice one equal-width vertical column `col` out of an X-Plane 10 multi-column sprite sheet.
    fn slice_column(&self, col: usize, total_cols: usize) -> Self {
        let cols = total_cols.max(1);
        let cw = (self.w as usize / cols).max(1);
        let x0 = col.min(cols - 1) * cw;
        let ch = self.h as usize;
        let mut rgba = vec![0u8; cw * ch * 4];
        let copy_w = cw.min((self.w as usize).saturating_sub(x0));
        for y in 0..ch {
            let src_row = (y * self.w as usize + x0) * 4;
            let dst_row = y * cw * 4;
            rgba[dst_row..dst_row + copy_w * 4]
                .copy_from_slice(&self.rgba[src_row..src_row + copy_w * 4]);
        }
        Self {
            w: cw as u32,
            h: self.h,
            rgba,
        }
    }

    fn has_visible_alpha(&self) -> bool {
        self.rgba.chunks_exact(4).any(|px| px[3] > 24)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    Adf,
    TwinFuel,
    SmallEngineGauge,
    Compass,
    Clock,
    Thermo,
    TailNum,
    Hobbs,
    RadioAudio,
    RadioNavCom1,
    RadioNavCom2,
    RadioAdf,
    RadioXpdr,
    AutopilotDisp,
    Garmin430,
    Garmin430Screen,
    FmsCdu,
    EfisHorizon,
    EfisHsi,
    EfisMap,
    EfisAirspeed,
    EfisAltitude,
    GenLed,
    GenNeedle,
    GenRotary,
}

struct PlacedInstrument {
    cx: f32,
    cy: f32,
    scale: f32,
    role: AnimRole,
    stem: String,
    is_self_lit: bool,
    dataref: String,
    digits: u8,
    decimals: u8,
    keyframes: Vec<(f32, f32)>,
    gauge_slot: Option<u8>,
    custom_limit: Option<CustomGaugeLimit>,
    /// Parsed from `<stem>.txt`: `(pivot_x, pivot_y)` for needle gauges, or `(pendulum_len, ball_y)` for Turn Coordinator.
    txt_p0: f32,
    txt_p1: f32,
    base: Option<SpriteImage>,
    l1: Option<SpriteImage>,
    l2: Option<SpriteImage>,
    l3: Option<SpriteImage>,
    l4: Option<SpriteImage>,
}

/// 1:1 X-Plane 10 Cockpit Panel Compositor.
///
/// Parses the aircraft's exact `PANEL_3D_BEGIN` / `PANEL_2D_BEGIN` layout from `.acf`,
/// resolves real X-Plane 10 instrument PNG sprite layers (`base.png`, `-1.png`..`-4.png`,
/// and `*_LIT` night layers) from `<xplane_dir>/Resources/bitmaps/cockpit/` with
/// `<aircraft_dir>/cockpit/` and `<aircraft_dir>/cockpit_3d/` overrides, composites all
/// static layers onto `Panel.png` and `Panel_LIT`, and animates live flight instruments
/// from `DataRefStore` every frame.
/// Live FMS/Airway/SimBrief route & TCAS/VATSIM traffic data projected into aircraft-relative
/// NM coordinates `(right_nm, fwd_nm)` for 3D Glass Cockpit Navigation Displays (ND).
#[derive(Debug, Clone)]
pub struct NdOverlay {
    /// Active route waypoints: `(right_nm, fwd_nm, ident)`.
    pub route_pts_nm: Vec<(f32, f32, String)>,
    /// Nearby AI / VATSIM / TCAS traffic: `(right_nm, fwd_nm, rel_alt_hundreds_ft)`.
    pub traffic_nm: Vec<(f32, f32, i32)>,
    /// Active ND display range in nautical miles (e.g. `20.0` or `40.0`).
    pub range_nm: f32,
}

impl Default for NdOverlay {
    fn default() -> Self {
        Self {
            route_pts_nm: Vec::new(),
            traffic_nm: Vec::new(),
            range_nm: 20.0,
        }
    }
}

pub struct DynamicCockpitPanel {
    width: u32,
    height: u32,
    tail_num: String,
    base_rgba: Vec<u8>,
    frame_rgba: Vec<u8>,
    base_lit_rgba: Vec<u8>,
    frame_lit_rgba: Vec<u8>,
    animated: Vec<PlacedInstrument>,
    pub nd_overlay: NdOverlay,
    texture: wgpu::Texture,
    lit_texture: wgpu::Texture,
    pub bind_group: Arc<wgpu::BindGroup>,
}

impl DynamicCockpitPanel {
    #[allow(clippy::too_many_arguments)]
    pub fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        flat_normal_view: &wgpu::TextureView,
        acf: &AcfAircraft,
        aircraft_dir: &Path,
        xplane_dir: &Path,
    ) -> Option<Self> {
        // For plugin-driven study-level airliners (e.g. Zibo 737-800X with >2000 conditional
        // C++/OpenGL panel instruments), prefer the aircraft's baked 1:1 `Panel_Preview.png`
        // canvas when present so all 6 glass displays, ISIS, clocks, MCP, radios, FMC CDUs & EFB
        // render 1:1 without unscripted plugin failure flags (`NO`).
        let preview_path = aircraft_dir.join("cockpit_3d/-PANELS-/Panel_Preview.png");
        let use_plugin_preview = acf.panel_instruments.len() > 2000 && preview_path.is_file();

        let panel_path = if use_plugin_preview {
            preview_path
        } else {
            [
                aircraft_dir.join("cockpit_3d/-PANELS-/Panel.png"),
                aircraft_dir.join("cockpit_3d/-PANELS-/Panel_General.png"),
                aircraft_dir.join("cockpit_3d/-PANELS-/Panel_Airliner.png"),
                aircraft_dir.join("cockpit/-PANELS-/Panel_General.png"),
                aircraft_dir.join("cockpit/-PANELS-/Panel_Airliner.png"),
                aircraft_dir.join("cockpit/-PANELS-/Panel.png"),
                aircraft_dir.join("cockpit/-PANELS-/panel.png"),
                aircraft_dir.join("COCKPIT/-PANELS-/Panel.png"),
                aircraft_dir.join("COCKPIT/-PANELS-/panel.png"),
                aircraft_dir.join("cockpit_3d/-PANELS-/Panel_Preview.png"),
            ]
            .into_iter()
            .find(|p| p.is_file())?
        };

        let img = image::open(&panel_path).ok()?.to_rgba8();
        let (width, height) = img.dimensions();
        let mut base_rgba = img.into_raw();
        // Dedicated emissive night-lighting texture (`t_lit`):
        // Metal panel background starts black so ONLY backlit gauges, LEDs, and EFIS CRTs glow at night.
        let mut base_lit_rgba = vec![0u8; (width * height * 4) as usize];
        for px in base_lit_rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }

        if use_plugin_preview {
            // Clear unused white margin area in top-left of Panel_Preview.png to black
            for y in 0..height.min(545) {
                for x in 0..width.min(960) {
                    let i = ((y * width + x) * 4) as usize;
                    if base_rgba[i] > 240 && base_rgba[i + 1] > 240 && base_rgba[i + 2] > 240 {
                        base_rgba[i] = 0;
                        base_rgba[i + 1] = 0;
                        base_rgba[i + 2] = 0;
                        base_rgba[i + 3] = 255;
                    }
                }
            }
            // Generate crisp self-illuminated CRT/LED night emissive mask directly from all lit displays
            let preview_sprite = SpriteImage {
                w: width,
                h: height,
                rgba: base_rgba.clone(),
            };
            let lit_preview = tint_lit_sprite(&preview_sprite, LitStyle::CrtScreen);
            base_lit_rgba.copy_from_slice(&lit_preview.rgba);
            for px in base_lit_rgba.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }

        // Build case-insensitive sprite catalog with exact X-Plane 10 override priority:
        // 1) Resources/bitmaps/cockpit/  2) <aircraft>/cockpit/  3) <aircraft>/cockpit_3d/
        let mut catalog: HashMap<String, PathBuf> = HashMap::new();
        index_pngs_recursive(&xplane_dir.join("Resources/bitmaps/cockpit"), &mut catalog);
        index_pngs_recursive(&aircraft_dir.join("cockpit"), &mut catalog);
        index_pngs_recursive(&aircraft_dir.join("COCKPIT"), &mut catalog);
        index_pngs_recursive(&aircraft_dir.join("cockpit_3d"), &mut catalog);

        let mut sprite_cache: HashMap<PathBuf, SpriteImage> = HashMap::new();
        let mut animated = Vec::new();
        let mut resolved_count = 0usize;

        for inst in &acf.panel_instruments {
            if use_plugin_preview {
                break;
            }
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
            // Evaluate X-Plane SHOW_EQUAL / SHOW_LESS / SHOW_GREATER conditional visibility rules
            // against a powered-on flight-ready baseline so failure flags (`NO`, red X) and
            // mutually exclusive EFIS modes do not stack on top of each other.
            if !inst.show_conditions.is_empty()
                && !inst.show_conditions.iter().all(show_condition_passes)
            {
                continue;
            }

            let Some(stem) = resolve_sprite_stem(&catalog, inst) else {
                continue;
            };
            // Skip explicit failure/NO-flag annunciator overlays when avionics are healthy
            if (stem.contains("_fail")
                || stem.contains("_err")
                || stem.ends_with("_no")
                || stem.starts_with("no_")
                || stem.contains("_no_")
                || stem.contains("warn_red")
                || stem.contains("inop")
                || stem.contains("red_x")
                || (stem.contains("flag") && !stem.contains("horizon")))
                && !stem.starts_with("rad_")
            {
                continue;
            }
            resolved_count += 1;

            let is_gen_led = inst.kind.eq_ignore_ascii_case("gen_led")
                || inst.kind.eq_ignore_ascii_case("gen_rolling");
            let is_gen_needle = inst.kind.eq_ignore_ascii_case("gen_needle");
            let is_gen_rotary = inst.kind.eq_ignore_ascii_case("gen_rotary")
                || inst.kind.eq_ignore_ascii_case("gen_annun")
                || inst.kind.eq_ignore_ascii_case("gen_annunc");
            let is_other_gen_strip = inst.kind.to_ascii_lowercase().starts_with("gen_")
                && !is_gen_led
                && !is_gen_needle
                && !is_gen_rotary;
            let role = if is_gen_led {
                AnimRole::GenLed
            } else if is_gen_needle {
                AnimRole::GenNeedle
            } else if is_gen_rotary {
                AnimRole::GenRotary
            } else {
                classify_instrument(&inst.kind, &stem)
            };
            let is_card_role = matches!(
                role,
                AnimRole::Attitude | AnimRole::EfisHorizon | AnimRole::Heading | AnimRole::EfisHsi
            );
            let is_self_lit = stem.starts_with("el_")
                || stem.starts_with("efis_")
                || stem.starts_with("garmin_")
                || stem.starts_with("rad_")
                || stem.contains("eicas")
                || stem.contains("ecam")
                || matches!(
                    role,
                    AnimRole::EfisHorizon
                        | AnimRole::EfisHsi
                        | AnimRole::EfisMap
                        | AnimRole::EfisAirspeed
                        | AnimRole::EfisAltitude
                        | AnimRole::Garmin430
                        | AnimRole::Garmin430Screen
                        | AnimRole::FmsCdu
                        | AnimRole::RadioAudio
                        | AnimRole::RadioNavCom1
                        | AnimRole::RadioNavCom2
                        | AnimRole::RadioAdf
                        | AnimRole::RadioXpdr
                        | AnimRole::AutopilotDisp
                        | AnimRole::Clock
                        | AnimRole::Thermo
                        | AnimRole::GenLed
                );
            let is_analog_gauge = stem.starts_with("asi_")
                || stem.starts_with("horizon_")
                || stem.starts_with("alt_")
                || stem.starts_with("vvi_")
                || stem == "dg"
                || stem.starts_with("dg_")
                || stem == "turn"
                || stem.starts_with("turn_")
                || stem.starts_with("vor_")
                || stem.starts_with("adf_")
                || stem.starts_with("rmi_")
                || stem.starts_with("engine_")
                || stem.starts_with("multi_")
                || stem.starts_with("fuel_")
                || stem.starts_with("compass_")
                || stem.starts_with("suction")
                || stem.starts_with("sqr_bat");
            let is_active_dial = matches!(
                role,
                AnimRole::Airspeed
                    | AnimRole::Attitude
                    | AnimRole::EfisHorizon
                    | AnimRole::Altimeter
                    | AnimRole::Vsi
                    | AnimRole::Heading
                    | AnimRole::EfisHsi
                    | AnimRole::TurnCoord
                    | AnimRole::Rpm
                    | AnimRole::VorObs
                    | AnimRole::Adf
                    | AnimRole::TwinFuel
                    | AnimRole::SmallEngineGauge
            );

            let base = load_layer(&catalog, &mut sprite_cache, &stem)
                .filter(|img| !is_font_strip(img, None, false));
            // For `gen_LED` / `gen_rolling` / `gen_rotary`, `-1.png` IS the glyph or frame strip we slice!
            let mut l1 = if is_gen_led || is_gen_rotary {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-1"))
            } else if is_other_gen_strip {
                None
            } else {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-1"))
                    .filter(|img| !is_font_strip(img, base.as_ref(), is_card_role))
            };
            // On active X-Plane 10 mechanical gauges, `-2.png` is ALWAYS the needle/pointer/indicator sheet
            // (including horizontal 44x8 / 60x8 pointers and multi-column 288x116 / 384x128 / 504x84 sheets).
            let mut l2 = if is_active_dial {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-2"))
            } else {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-2"))
                    .filter(|img| !is_font_strip(img, base.as_ref(), is_card_role))
            };
            let mut l3 = if is_active_dial {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-3"))
            } else {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-3"))
                    .filter(|img| !is_font_strip(img, base.as_ref(), is_card_role))
            };
            // In X-Plane 10, -4.png on HSIs, VVIs, Altimeters, ASIs, radios, clocks, thermos,
            // engine gauges, Orbiters, and EFIS displays is a numeric font atlas (`0123456789...`),
            // never a direct visual dial overlay.
            let skip_l4 = should_skip_layer4_font_atlas(&stem);
            let mut l4 = if skip_l4 {
                None
            } else {
                load_layer(&catalog, &mut sprite_cache, &format!("{stem}-4"))
                    .filter(|img| !is_font_strip(img, base.as_ref(), false))
                    .filter(|img| !is_digit_glyph_strip(img.w, img.h))
            };

            // Parse companion `<stem>.txt` for exact X-Plane 10 needle pivot `(x, y)` or Turn Coordinator pendulum.
            let (txt_p0, txt_p1) = catalog
                .get(&stem)
                .and_then(|p| parse_instrument_txt(p))
                .unwrap_or_else(|| {
                    if role == AnimRole::TurnCoord {
                        (200.0, -25.0)
                    } else if role == AnimRole::TwinFuel {
                        (-37.0, 0.0)
                    } else {
                        (0.0, 0.0)
                    }
                });

            // 1:1 X-Plane 10 multi-column `-2.png` sprite slicing for all Standard Six, VOR/ADF & Twin Fuel gauges:
            match role {
                AnimRole::Airspeed => {
                    if let Some(ref s2) = l2 {
                        if s2.w >= 30 && s2.h >= 60 && s2.w % 3 == 0 {
                            l2 = Some(s2.slice_column(0, 3));
                        } else if s2.w >= 24 && s2.h >= 60 && s2.w % 2 == 0 {
                            l2 = Some(s2.slice_column(0, 2));
                        }
                    }
                }
                AnimRole::Attitude | AnimRole::EfisHorizon => {
                    if let Some(ref s2) = l2 {
                        if s2.h > 0 && s2.w >= s2.h * 4 {
                            // Col 0 of 6 = fixed miniature orange airplane reference `-v-`
                            l2 = Some(s2.slice_column(0, 6));
                        }
                    }
                }
                AnimRole::Altimeter => {
                    if let Some(s2) = l2.take() {
                        if s2.w >= 48 && s2.w % 4 == 0 {
                            // X-Plane 10 altimeters pack 4 columns in `-2.png`:
                            // Col 0 = 100-ft needle, Col 1 = 1000-ft needle, Col 2 = 10,000-ft disk/needle, Col 3 = bug.
                            let c0 = s2.slice_column(0, 4);
                            let c1 = s2.slice_column(1, 4);
                            let c2 = s2.slice_column(2, 4);
                            l1 = c0.has_visible_alpha().then_some(c0);
                            l2 = c1.has_visible_alpha().then_some(c1);
                            l3 = c2.has_visible_alpha().then_some(c2);
                        } else {
                            l1 = Some(s2);
                            l3 = None;
                        }
                    }
                }
                AnimRole::Vsi => {
                    if let Some(ref s2) = l2 {
                        if s2.w >= 30 && s2.h >= 60 && s2.w % 3 == 0 {
                            l2 = Some(s2.slice_column(0, 3));
                        }
                    }
                }
                AnimRole::TurnCoord => {
                    if let Some(s2) = l2.take() {
                        if s2.w >= 24 && s2.h >= 48 {
                            // `turn-2.png` (52x86) / `needle-2.png` (32x86):
                            // Left half = miniature airplane/turn needle, Right half = black slip-skid ball!
                            l1 = Some(s2.slice_column(0, 2));
                            l2 = Some(s2.slice_column(1, 2));
                        } else {
                            l1 = Some(s2);
                        }
                    }
                }
                AnimRole::Heading => {
                    let is_dg = stem == "dg" || stem.starts_with("dg_");
                    if !is_dg {
                        if let Some(ref s2) = l2 {
                            if s2.h > 0 && s2.w >= s2.h * 2 {
                                // `HSI_*-2.png` (384x128 / 336x122) packs 6 columns: Col 0 = dead-centered Course Arrow + CDI scale!
                                l2 = Some(s2.slice_column(0, 6));
                            }
                        }
                        // HSI `-3.png` is a flags/annunciators sheet, never a raw dial overlay
                        l3 = None;
                    }
                }
                AnimRole::VorObs => {
                    if let Some(s2) = l2.take() {
                        if s2.w >= 64 && s2.w % 6 == 0 {
                            // `VOR_*-2.png` (96x80) packs 6 columns: Col 0 = vertical CDI needle, Col 1 = GS needle.
                            l2 = Some(s2.slice_column(0, 6));
                            l4 = Some(s2.slice_column(1, 6));
                        } else {
                            l2 = Some(s2);
                        }
                    }
                }
                AnimRole::Adf => {
                    if let Some(ref s2) = l2 {
                        if s2.w >= 20 && s2.h >= 48 && s2.w % 2 == 0 {
                            // `ADF_conven1_GA-2.png` / `RMI_*-2.png` (24x84): Col 0 = primary yellow ADF pointer.
                            l2 = Some(s2.slice_column(0, 2));
                        }
                    }
                }
                AnimRole::TwinFuel => {
                    if let Some(s2) = l2.take() {
                        if s2.w >= 16 && s2.h >= 40 && s2.w % 2 == 0 {
                            // `fuel_round_twin_GA-2.png` (24x74): Col 0 = left tank needle, Col 1 = right tank needle.
                            l1 = Some(s2.slice_column(0, 2));
                            l2 = Some(s2.slice_column(1, 2));
                        } else {
                            l1 = Some(s2);
                        }
                    }
                    l3 = None;
                }
                _ => {}
            }

            let gauge_slot = gauge_limit_slot(&inst.kind, &stem, role);
            let custom_limit = gauge_slot.and_then(|slot| acf.custom_round_limits.get(&slot).copied());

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
                // Bake night emissive base layer (real *_LIT if present, else CRT glow or warm analog backlight)
                if let Some(lit_base) = load_layer(&catalog, &mut sprite_cache, &format!("{stem}_lit"))
                    .filter(|img| !is_font_strip(img, Some(b), false))
                {
                    blit_sprite(&mut base_lit_rgba, width, height, &lit_base, cx, cy, inst.size, 0.0, 0.0, 0.0, None);
                } else if is_self_lit && !stem.starts_with("rad_") {
                    let lit_crt = tint_lit_sprite(b, LitStyle::CrtScreen);
                    blit_sprite(&mut base_lit_rgba, width, height, &lit_crt, cx, cy, inst.size, 0.0, 0.0, 0.0, None);
                } else if is_analog_gauge {
                    let lit_dial = tint_lit_sprite(b, LitStyle::WarmAnalog);
                    blit_sprite(&mut base_lit_rgba, width, height, &lit_dial, cx, cy, inst.size, 0.0, 0.0, 0.0, None);
                }
            }

            if role == AnimRole::Static {
                // Bake non-font static sub-layers once so per-frame cost is zero (never bake raw 0123456789 glyph strips!)
                for layer in [&l1, &l2, &l3, &l4].into_iter().flatten() {
                    if is_digit_glyph_strip(layer.w, layer.h) {
                        continue;
                    }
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
                    if is_self_lit && !stem.starts_with("rad_") {
                        let lit_l = tint_lit_sprite(layer, LitStyle::CrtScreen);
                        blit_sprite(&mut base_lit_rgba, width, height, &lit_l, cx, cy, inst.size, 0.0, 0.0, 0.0, None);
                    } else if is_analog_gauge {
                        let lit_l = tint_lit_sprite(layer, LitStyle::WarmAnalog);
                        blit_sprite(&mut base_lit_rgba, width, height, &lit_l, cx, cy, inst.size, 0.0, 0.0, 0.0, None);
                    }
                }
            } else {
                animated.push(PlacedInstrument {
                    cx,
                    cy,
                    scale: inst.size,
                    role,
                    stem,
                    is_self_lit,
                    dataref: inst.dataref.clone(),
                    digits: inst.digits,
                    decimals: inst.decimals,
                    keyframes: inst.keyframes.clone(),
                    gauge_slot,
                    custom_limit,
                    txt_p0,
                    txt_p1,
                    base,
                    l1,
                    l2,
                    l3,
                    l4,
                });
            }
        }

        let frame_rgba = base_rgba.clone();
        let frame_lit_rgba = base_lit_rgba.clone();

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
        let lit_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("dynamic_cockpit_panel_lit"),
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
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &lit_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &frame_lit_rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: Some(height),
            },
            size,
        );

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let lit_view = lit_texture.create_view(&wgpu::TextureViewDescriptor::default());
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
                    resource: wgpu::BindingResource::TextureView(&lit_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(flat_normal_view),
                },
            ],
        }));

        log::info!(
            "Loaded 1:1 X-Plane cockpit panel {:?} ({}x{}, {}/{} instruments resolved, {} animated, LIT=enabled)",
            panel_path.file_name().unwrap_or_default(),
            width,
            height,
            resolved_count,
            acf.panel_instruments.len(),
            animated.len()
        );

        let raw_tail = acf
            .properties
            .get("acf/_tailnum")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "N172SP".to_string());

        Some(Self {
            width,
            height,
            tail_num: raw_tail,
            base_rgba,
            frame_rgba,
            base_lit_rgba,
            frame_lit_rgba,
            animated,
            nd_overlay: NdOverlay::default(),
            texture,
            lit_texture,
            bind_group,
        })
    }

    /// Composite live animated instrument layers from `DataRefStore` onto `Panel.png` & `Panel_LIT` and upload.
    pub fn update(&mut self, queue: &wgpu::Queue, dr: &DataRefStore) {
        self.frame_rgba.copy_from_slice(&self.base_rgba);
        self.frame_lit_rgba.copy_from_slice(&self.base_lit_rgba);

        let ias = dr.get("sim/flightmodel/position/indicated_airspeed");
        let pitch_deg = dr.get("sim/flightmodel/position/theta");
        let roll_deg = dr.get("sim/flightmodel/position/phi");
        let hdg_deg = dr.get("sim/flightmodel/position/psi");
        let rpm = dr.get("sim/flightmodel/engine/POINT_tacrad[0]") * 60.0 / std::f32::consts::TAU;
        let vsi_fpm = dr.get("sim/cockpit2/gauges/indicators/vvi_fpm_pilot");
        let alt_ft = dr.get("sim/cockpit2/gauges/indicators/altitude_ft_pilot");
        let nav1_hdef = dr.get("sim/cockpit/radios/nav1_hdef_dot");
        let nav1_vdef = dr.get("sim/cockpit/radios/nav1_vdef_dot");
        let hdg_bug_deg = dr.get("sim/cockpit2/autopilot/heading_dial_deg_mag_pilot");
        let fd_pitch_deg = dr.get("sim/cockpit2/autopilot/flight_director_pitch_deg");
        let fd_roll_deg = dr.get("sim/cockpit2/autopilot/flight_director_roll_deg");
        let n1_pct = dr.get("sim/cockpit2/engine/indicators/N1_percent[0]");
        let n2_pct = dr.get("sim/cockpit2/engine/indicators/N2_percent[0]");
        let egt_c = dr.get("sim/cockpit2/engine/indicators/EGT_deg_C[0]");
        let com1_hz = dr.get("sim/cockpit/radios/com1_freq_hz");
        let nav1_hz = dr.get("sim/cockpit/radios/nav1_freq_hz");
        let com2_hz = dr.get("sim/cockpit/radios/com2_freq_hz");
        let nav2_hz = dr.get("sim/cockpit/radios/nav2_freq_hz");
        let xpdr_code = dr.get("sim/cockpit/radios/transponder_code");
        let raw_bright = dr.get("sim/cockpit2/switches/instrument_brightness_ratio");
        let brightness = if raw_bright <= 0.0 {
            0.85
        } else {
            raw_bright.clamp(0.05, 1.0)
        };

        let w = self.width;
        let h = self.height;

        let mut garmin_bezel_idx: u8 = 0;
        let mut garmin_screen_idx: u8 = 0;
        for inst in &self.animated {
            let clip_r = inst
                .base
                .as_ref()
                .map(|b| b.w.min(b.h) as f32 * 0.45 * inst.scale)
                .unwrap_or(52.0 * inst.scale);
            let lit_tint = if inst.is_self_lit {
                [255, 255, 255]
            } else {
                [
                    (255.0 * brightness) as u8,
                    (172.0 * brightness) as u8,
                    (96.0 * brightness) as u8,
                ]
            };

            match inst.role {
                AnimRole::Airspeed => {
                    // X-Plane 10 standard Airspeed indicators pack 3 columns in `-2.png` (pre-sliced to Col 0 needle!).
                    let ang_deg = if let Some(lim) = inst.custom_limit {
                        lim.angle_deg(ias.max(0.0))
                    } else {
                        // Authentic GA 200-kt dial curve matching `ASI_preset_GA_200.png`
                        let k = ias.clamp(0.0, 200.0);
                        if k <= 40.0 {
                            k / 40.0 * 45.0
                        } else if k <= 100.0 {
                            45.0 + (k - 40.0) / 60.0 * 120.0
                        } else {
                            165.0 + (k - 100.0) / 100.0 * 150.0
                        }
                    };
                    let ang = ang_deg.to_radians();
                    if let Some(needle) = inst.l2.as_ref().or(inst.l1.as_ref()) {
                        blit_sprite(&mut self.frame_rgba, w, h, needle, inst.cx, inst.cy, inst.scale, ang, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, needle, inst.cx, inst.cy, inst.scale, ang, 0.0, 0.0, None, lit_tint);
                    } else {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.82, ang - std::f32::consts::FRAC_PI_2, [245, 245, 245, 255]);
                        draw_needle(&mut self.frame_lit_rgba, w, h, inst.cx, inst.cy, clip_r * 0.82, ang - std::f32::consts::FRAC_PI_2, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Attitude | AnimRole::EfisHorizon => {
                    // Authentic 1:1 X-Plane 10 Artificial Horizon:
                    // `l1` = sky/ground card (banks & pitches), `l3` = outer bank-angle ring (banks with `bank_rad`),
                    // `l2` = pre-sliced Col 0 fixed orange miniature airplane `-v-` (STATIC, rot=0 on top!).
                    let bank_rad = -roll_deg.to_radians();
                    let pitch_px = (pitch_deg.clamp(-30.0, 30.0)) * 2.2 * inst.scale;
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.90));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, pitch_px, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, pitch_px, clip, lit_tint);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, 0.0, Some((inst.cx, inst.cy, clip_r * 1.02)));
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, bank_rad, 0.0, 0.0, Some((inst.cx, inst.cy, clip_r * 1.02)), lit_tint);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None, lit_tint);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                    if inst.role == AnimRole::EfisHorizon {
                        // Live Boeing/Airliner PFD: green FMA, live FD crossbars, ILS LOC/GS diamonds & IAS/ALT readouts
                        let fma_x = (inst.cx - clip_r * 0.85) as i32;
                        let fma_y = (inst.cy - clip_r * 1.15) as i32;
                        let fd_dy = ((pitch_deg - fd_pitch_deg).clamp(-15.0, 15.0)) * 1.1 * inst.scale;
                        let fd_dx = ((fd_roll_deg - roll_deg).clamp(-20.0, 20.0)) * 0.8 * inst.scale;
                        let loc_x = inst.cx + (nav1_hdef.clamp(-2.5, 2.5) / 2.5) * clip_r * 0.65;
                        let loc_y = inst.cy + clip_r * 0.96;
                        let gs_x = inst.cx + clip_r * 0.96;
                        let gs_y = inst.cy - (nav1_vdef.clamp(-2.5, 2.5) / 2.5) * clip_r * 0.65;
                        let ias_txt = format!("{:03}", ias.max(0.0).round() as i32);
                        let alt_txt = format!("{:04}", (alt_ft.max(0.0) / 10.0).round() as i32 * 10);
                        for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                            draw_text_5x7(buf, w, h, fma_x, fma_y, "THR LNAV VNAV", 1, [70, 255, 110, 255]);
                            // Live magenta Flight Director crossbars
                            draw_line(buf, w, h, inst.cx - 18.0 * inst.scale, inst.cy + fd_dy, inst.cx + 18.0 * inst.scale, inst.cy + fd_dy, [245, 70, 235, 255]);
                            draw_line(buf, w, h, inst.cx + fd_dx, inst.cy - 18.0 * inst.scale, inst.cx + fd_dx, inst.cy + 18.0 * inst.scale, [245, 70, 235, 255]);
                            // Live ILS Localizer & Glideslope deviation diamonds
                            draw_line(buf, w, h, inst.cx - clip_r * 0.65, loc_y, inst.cx + clip_r * 0.65, loc_y, [180, 190, 200, 255]);
                            fill_rect(buf, w, h, loc_x as i32 - 3, loc_y as i32 - 3, 6, 6, [245, 70, 235, 255]);
                            draw_line(buf, w, h, gs_x, inst.cy - clip_r * 0.65, gs_x, inst.cy + clip_r * 0.65, [180, 190, 200, 255]);
                            fill_rect(buf, w, h, gs_x as i32 - 3, gs_y as i32 - 3, 6, 6, [245, 70, 235, 255]);
                            // Compact live IAS & ALT boxes on PFD flanks
                            draw_text_5x7(buf, w, h, (inst.cx - clip_r * 1.15) as i32, (inst.cy - 4.0) as i32, &ias_txt, 1, [80, 255, 120, 255]);
                            draw_text_5x7(buf, w, h, (inst.cx + clip_r * 0.72) as i32, (inst.cy - 4.0) as i32, &alt_txt, 1, [80, 255, 120, 255]);
                        }
                    }
                }
                AnimRole::Altimeter => {
                    // Pre-sliced 4-column `alt_*-2.png`: `l3` = 10,000-ft disk, `l2` = 1,000-ft broad needle, `l1` = 100-ft slender needle.
                    let ang_100 = ((alt_ft.rem_euclid(1000.0)) / 1000.0 * 360.0).to_radians();
                    let ang_1k = ((alt_ft.rem_euclid(10_000.0)) / 10_000.0 * 360.0).to_radians();
                    let ang_10k = ((alt_ft.rem_euclid(100_000.0)) / 100_000.0 * 360.0).to_radians();
                    // Kollsman baro window (`29.92`) on right side of altimeter — drawn BEHIND the needles!
                    let bx = (inst.cx + clip_r * 0.30) as i32;
                    let by = (inst.cy - 3.0) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, bx, by, "29.92", 1, [235, 235, 235, 255]);
                    draw_text_5x7(&mut self.frame_lit_rgba, w, h, bx, by, "29.92", 1, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                    let mut drew_sprite = false;
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, ang_10k, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, ang_10k, 0.0, 0.0, None, lit_tint);
                        drew_sprite = true;
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, ang_1k, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, ang_1k, 0.0, 0.0, None, lit_tint);
                        drew_sprite = true;
                    }
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, ang_100, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, ang_100, 0.0, 0.0, None, lit_tint);
                        drew_sprite = true;
                    }
                    if !drew_sprite {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.56, ang_1k - std::f32::consts::FRAC_PI_2, [230, 230, 230, 255]);
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.84, ang_100 - std::f32::consts::FRAC_PI_2, [255, 255, 255, 255]);
                        draw_needle(&mut self.frame_lit_rgba, w, h, inst.cx, inst.cy, clip_r * 0.56, ang_1k - std::f32::consts::FRAC_PI_2, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                        draw_needle(&mut self.frame_lit_rgba, w, h, inst.cx, inst.cy, clip_r * 0.84, ang_100 - std::f32::consts::FRAC_PI_2, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Vsi => {
                    // Authentic X-Plane 10 VSI: 0 fpm at 9 o'clock (-90 deg), pre-sliced Col 0 of `VVI_*-2.png`.
                    let ang_deg = if let Some(lim) = inst.custom_limit {
                        lim.angle_deg(vsi_fpm)
                    } else {
                        -90.0 + (vsi_fpm / 2000.0).clamp(-1.0, 1.0) * 165.0
                    };
                    let ang = ang_deg.to_radians();
                    if let Some(needle) = inst.l2.as_ref().or(inst.l1.as_ref()) {
                        blit_sprite(&mut self.frame_rgba, w, h, needle, inst.cx, inst.cy, inst.scale, ang, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, needle, inst.cx, inst.cy, inst.scale, ang, 0.0, 0.0, None, lit_tint);
                    } else {
                        draw_needle(&mut self.frame_rgba, w, h, inst.cx, inst.cy, clip_r * 0.80, ang - std::f32::consts::FRAC_PI_2, [245, 245, 245, 255]);
                        draw_needle(&mut self.frame_lit_rgba, w, h, inst.cx, inst.cy, clip_r * 0.80, ang - std::f32::consts::FRAC_PI_2, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                    }
                }
                AnimRole::Heading | AnimRole::EfisHsi => {
                    let card_rad = -hdg_deg.to_radians();
                    let bug_rad = (hdg_bug_deg - hdg_deg).to_radians();
                    let clip = Some((inst.cx, inst.cy, clip_r));
                    if inst.role == AnimRole::Heading {
                        let is_dg = inst.stem == "dg" || inst.stem.starts_with("dg_");
                        if let Some(ref l1) = inst.l1 {
                            blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, card_rad, 0.0, 0.0, clip);
                            blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, card_rad, 0.0, 0.0, clip, lit_tint);
                        }
                        if let Some(ref l2) = inst.l2 {
                            // DG: orange heading bug rotates with `(hdg_bug - hdg)`;
                            // Mechanical HSI: pre-sliced Col 0 of 6 (Course Arrow + CDI plate) rotates cleanly inside the rose.
                            let l2_rot = if is_dg { bug_rad } else { card_rad };
                            blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, l2_rot, 0.0, 0.0, clip);
                            blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, l2_rot, 0.0, 0.0, clip, lit_tint);
                        }
                        if is_dg {
                            // `DG-3.png`: static foreground white airplane silhouette + cardinal lubber ticks
                            if let Some(ref l3) = inst.l3 {
                                blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                                blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None, lit_tint);
                            }
                        }
                    } else {
                        // Glass EFIS / EHSI: clear CRT interior so raw sprite font strips (e.g. HSI_glass_BC-4.png) never bleed through
                        let hdg_str = format!("{:03}", ((hdg_deg.rem_euclid(360.0)).round() as i32) % 360);
                        let tx = (inst.cx - 10.0 * inst.scale) as i32;
                        let ty = (inst.cy - clip_r * 0.92) as i32;
                        let rel_bug = ((hdg_bug_deg - hdg_deg + 540.0).rem_euclid(360.0) - 180.0).clamp(-60.0, 60.0);
                        let bug_ang = (-90.0 + rel_bug).to_radians();
                        let bug_x = inst.cx + bug_ang.cos() * clip_r * 0.92;
                        let bug_y = (inst.cy + clip_r * 0.35) + bug_ang.sin() * clip_r * 0.92;
                        for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                            fill_rect(
                                buf,
                                w,
                                h,
                                (inst.cx - clip_r * 1.05) as i32,
                                (inst.cy - clip_r * 1.05) as i32,
                                (clip_r * 2.10) as i32,
                                (clip_r * 2.10) as i32,
                                [6, 9, 14, 255],
                            );
                            // Green ND compass rose arc + range rings + live magenta HDG bug + KSEA/SEA waypoints
                            draw_arc(buf, w, h, inst.cx, inst.cy + clip_r * 0.35, clip_r * 0.92, -155.0, -25.0, [220, 235, 225, 255]);
                            draw_arc(buf, w, h, inst.cx, inst.cy + clip_r * 0.35, clip_r * 0.56, -150.0, -30.0, [95, 195, 125, 255]);
                            draw_line(buf, w, h, inst.cx, inst.cy + clip_r * 0.35, bug_x, bug_y, [245, 70, 235, 255]);
                            fill_rect(buf, w, h, bug_x as i32 - 3, bug_y as i32 - 3, 6, 6, [245, 70, 235, 255]);
                            draw_text_5x7(buf, w, h, tx, ty, &hdg_str, 1, [60, 255, 110, 255]);
                            draw_text_5x7(buf, w, h, (inst.cx + clip_r * 0.16) as i32, (inst.cy - clip_r * 0.45) as i32, "KSEA", 1, [70, 235, 255, 255]);
                            draw_text_5x7(buf, w, h, (inst.cx - clip_r * 0.65) as i32, (inst.cy - clip_r * 0.25) as i32, "SEA", 1, [70, 235, 255, 255]);
                            draw_nd_route_and_tcas(
                                buf,
                                w,
                                h,
                                inst.cx,
                                inst.cy + clip_r * 0.35,
                                clip_r * 0.90,
                                &self.nd_overlay,
                                Some((
                                    (inst.cx - clip_r) as i32,
                                    (inst.cy - clip_r) as i32,
                                    (inst.cx + clip_r) as i32,
                                    (inst.cy + clip_r) as i32,
                                )),
                            );
                        }
                    }
                }
                AnimRole::TurnCoord => {
                    // Authentic 1:1 X-Plane 10 Turn Coordinator:
                    // `l1` = pre-sliced left half of `turn-2.png` (sideways airplane -> rotate +90 deg + bank!),
                    // `l2` = pre-sliced right half of `turn-2.png` (black slip ball inside curved tube at `-txt_p1`!),
                    // `l3` = `turn-3.png` STATIC foreground bezel (`D.C. ELEC.`, `L`, `R`, center pivot dot & cage marks).
                    let bank_rad = (roll_deg.clamp(-30.0, 30.0) * 0.65).to_radians();
                    let is_airplane_coord = !inst.stem.contains("needle");
                    let plane_rot = if is_airplane_coord {
                        std::f32::consts::FRAC_PI_2 + bank_rad
                    } else {
                        bank_rad
                    };
                    let slip_deg = dr.get("sim/cockpit2/gauges/indicators/slip_deg").clamp(-12.0, 12.0);
                    let pend_len = inst.txt_p0.abs().max(60.0) * inst.scale;
                    let ball_base_y = -inst.txt_p1 * inst.scale;
                    let slip_rad = (slip_deg * 0.6).to_radians();
                    let slip_x = (pend_len * slip_rad.sin()).clamp(-22.0 * inst.scale, 22.0 * inst.scale);
                    let slip_y = ball_base_y - pend_len * (1.0 - slip_rad.cos());
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.94));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, plane_rot, 0.0, 0.0, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, plane_rot, 0.0, 0.0, clip, lit_tint);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, slip_x, slip_y, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, slip_x, slip_y, clip, lit_tint);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None, lit_tint);
                    }
                }
                AnimRole::Rpm => {
                    let rpm_eff = if rpm > 50.0 { rpm } else { 1000.0 };
                    let ang = if let Some(lim) = inst.custom_limit {
                        lim.angle_deg(rpm_eff).to_radians()
                    } else {
                        (-125.0 + (rpm_eff / 3000.0).clamp(0.0, 1.0) * 245.0).to_radians()
                    };
                    let px = inst.cx + inst.txt_p0 * inst.scale;
                    let py = inst.cy - inst.txt_p1 * inst.scale;
                    if let Some(needle) = inst.l2.as_ref().or(inst.l1.as_ref()) {
                        blit_sprite(&mut self.frame_rgba, w, h, needle, px, py, inst.scale, ang, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, needle, px, py, inst.scale, ang, 0.0, 0.0, None, lit_tint);
                    } else {
                        draw_needle(&mut self.frame_rgba, w, h, px, py, clip_r * 0.78, ang - std::f32::consts::FRAC_PI_2, [245, 245, 245, 255]);
                        draw_needle(&mut self.frame_lit_rgba, w, h, px, py, clip_r * 0.78, ang - std::f32::consts::FRAC_PI_2, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                    }
                }
                AnimRole::TwinFuel => {
                    // Authentic 1:1 X-Plane 10 `fuel_round_twin_GA`:
                    // Left needle (`l1`) pivots at `(cx + txt_p0, cy - txt_p1)` (`cx - 37`) sweeping +135..+45 deg,
                    // Right needle (`l2`) pivots at `(cx - txt_p0, cy - txt_p1)` (`cx + 37`) sweeping -135..-45 deg!
                    let f0 = dr.get("sim/cockpit2/fuel/fuel_quantity[0]");
                    let f1 = dr.get("sim/cockpit2/fuel/fuel_quantity[1]");
                    let frac_l = if f0 > 0.1 { (f0 / 75.0).clamp(0.05, 1.0) } else { 0.72 };
                    let frac_r = if f1 > 0.1 { (f1 / 75.0).clamp(0.05, 1.0) } else { 0.72 };
                    let piv_dx = inst.txt_p0 * inst.scale;
                    let piv_dy = -inst.txt_p1 * inst.scale;
                    let ang_l = (135.0 - frac_l * 90.0).to_radians();
                    let ang_r = (-135.0 + frac_r * 90.0).to_radians();
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.92));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx + piv_dx, inst.cy + piv_dy, inst.scale, ang_l, 0.0, 0.0, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx + piv_dx, inst.cy + piv_dy, inst.scale, ang_l, 0.0, 0.0, clip, lit_tint);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx - piv_dx, inst.cy + piv_dy, inst.scale, ang_r, 0.0, 0.0, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx - piv_dx, inst.cy + piv_dy, inst.scale, ang_r, 0.0, 0.0, clip, lit_tint);
                    }
                }
                AnimRole::SmallEngineGauge => {
                    // Universal 1:1 X-Plane 10 round/side engine & system gauge driven by `.acf` `P acf/_cus_rnd_*`!
                    // Covers EGT, FF, OilT, OilP, Vacuum/Suction, Battery Amps/Volts, N1/N2/ITT/TRQ/CHT/MP/HydP/AOA.
                    let val = read_gauge_value(inst.gauge_slot, dr, rpm, n1_pct, n2_pct, egt_c);
                    let ang = if let Some(lim) = inst.custom_limit {
                        lim.angle_deg(val).to_radians()
                    } else {
                        let frac = (0.48 + (rpm / 3200.0).clamp(0.0, 0.32)).clamp(0.15, 0.85);
                        (-45.0 + frac * 90.0).to_radians()
                    };
                    let px = inst.cx + inst.txt_p0 * inst.scale;
                    let py = inst.cy - inst.txt_p1 * inst.scale;
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, px, py, inst.scale, ang, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, px, py, inst.scale, ang, 0.0, 0.0, None, lit_tint);
                    }
                    if let Some(ref l3) = inst.l3 {
                        // Static foreground cover/bezel (e.g. `sqr_batt_amps-3.png`) — never spin a cover plate!
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None, lit_tint);
                    }
                }
                AnimRole::Compass => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(72.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(36.0);
                    let sx = (inst.cx - bw * 0.36) as i32;
                    let sy = (inst.cy - bh * 0.24) as i32;
                    let hdg_i = ((hdg_deg.rem_euclid(360.0)).round() as i32) % 360;
                    let card = format!("{:02}  {:02}  {:02}", (hdg_i + 330) % 360 / 10, hdg_i / 10, (hdg_i + 30) % 360 / 10);
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        fill_rect(buf, w, h, sx, sy, (bw * 0.72) as i32, (bh * 0.48) as i32, [14, 16, 18, 255]);
                        draw_text_5x7(buf, w, h, sx + 4, sy + 5, &card, 1, [235, 235, 235, 255]);
                        draw_line(buf, w, h, inst.cx, sy as f32, inst.cx, (sy as f32) + bh * 0.48, [255, 210, 60, 255]);
                    }
                }
                AnimRole::Clock => {
                    // Authentic X-Plane 10 `ins_chrono_GA`: live HH:MM digital clock line (zero overlapping box!)
                    let sec = dr.get("sim/time/local_time_sec");
                    let clk = if sec > 1.0 {
                        let mins = (sec / 60.0).floor() as i32;
                        format!("{:02}:{:02}", (mins / 60).rem_euclid(24), mins.rem_euclid(60))
                    } else {
                        "15:11".to_string()
                    };
                    let sx = inst.cx as i32 - 15;
                    let sy = inst.cy as i32 - 4;
                    draw_text_5x7(&mut self.frame_rgba, w, h, sx, sy, &clk, 1, [14, 20, 12, 255]);
                    draw_text_5x7(&mut self.frame_lit_rgba, w, h, sx, sy, &clk, 1, [160, 210, 145, 255]);
                }
                AnimRole::Thermo => {
                    // Authentic X-Plane 10 `ins_thermo_dig`: ONLY the live OAT temperature readout!
                    let oat = dr.get("sim/weather/temperature_ambient_c");
                    let oat_c = if oat.abs() < 0.01 { 15.0 } else { oat };
                    let txt = format!("{}C", oat_c.round() as i32);
                    let sx = inst.cx as i32 - 9;
                    let sy = inst.cy as i32 - 4;
                    draw_text_5x7(&mut self.frame_rgba, w, h, sx, sy, &txt, 1, [14, 20, 12, 255]);
                    draw_text_5x7(&mut self.frame_lit_rgba, w, h, sx, sy, &txt, 1, [160, 210, 145, 255]);
                }
                AnimRole::TailNum => {
                    let tx = (inst.cx - 22.0 * inst.scale) as i32;
                    let ty = (inst.cy - 4.0) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, &self.tail_num, 1, [230, 232, 236, 255]);
                    draw_text_5x7(&mut self.frame_lit_rgba, w, h, tx, ty, &self.tail_num, 1, [lit_tint[0], lit_tint[1], lit_tint[2], 255]);
                }
                AnimRole::Hobbs => {
                    let tx = (inst.cx - 14.0 * inst.scale) as i32;
                    let ty = (inst.cy - 4.0) as i32;
                    fill_rect(&mut self.frame_rgba, w, h, tx - 2, ty - 1, 30, 9, [22, 22, 24, 255]);
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, "6880", 1, [235, 235, 235, 255]);
                }
                AnimRole::RadioAudio => {
                    // Crisp green/blue/amber O/M/I & COM1/NAV1/ADF1/DME LEDs on Audio Panel
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(200.0);
                    let y = (inst.cy - 6.0) as i32;
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        fill_rect(buf, w, h, (inst.cx - bw * 0.36) as i32, y, 5, 5, [55, 165, 255, 255]);
                        fill_rect(buf, w, h, (inst.cx - bw * 0.28) as i32, y, 5, 5, [255, 195, 45, 255]);
                        fill_rect(buf, w, h, (inst.cx - bw * 0.04) as i32, y, 4, 4, [65, 245, 95, 255]);
                        fill_rect(buf, w, h, (inst.cx + bw * 0.12) as i32, y, 4, 4, [65, 245, 95, 255]);
                        fill_rect(buf, w, h, (inst.cx + bw * 0.28) as i32, y, 4, 4, [65, 245, 95, 255]);
                    }
                }
                AnimRole::VorObs => {
                    // Pre-sliced 6-col `VOR_*-2.png`: `l2` = vertical CDI bar, `l4` = horizontal GS bar (rotated +90 deg).
                    let cdi_px = nav1_hdef.clamp(-2.5, 2.5) * 9.0 * inst.scale;
                    let gs_px = -nav1_vdef.clamp(-2.5, 2.5) * 9.0 * inst.scale;
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.88));
                    let inner_clip = Some((inst.cx, inst.cy, clip_r * 0.68));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, clip, lit_tint);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, cdi_px, 0.0, inner_clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, 0.0, cdi_px, 0.0, inner_clip, lit_tint);
                    }
                    if let Some(ref l4) = inst.l4 {
                        blit_sprite(&mut self.frame_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, std::f32::consts::FRAC_PI_2, 0.0, gs_px, inner_clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l4, inst.cx, inst.cy, inst.scale, std::f32::consts::FRAC_PI_2, 0.0, gs_px, inner_clip, lit_tint);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None, lit_tint);
                    }
                }
                AnimRole::Adf => {
                    // Authentic X-Plane 10 ADF / RMI: compass card (`l1`) + pre-sliced single yellow ADF arrow (`l2`).
                    let adf_rel_deg = dr.get("sim/cockpit/radios/adf1_dir_degt");
                    let needle_rad = (if adf_rel_deg.abs() < 0.01 { 90.0 } else { adf_rel_deg }).to_radians();
                    let clip = Some((inst.cx, inst.cy, clip_r * 0.90));
                    if let Some(ref l1) = inst.l1 {
                        blit_sprite(&mut self.frame_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l1, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, clip, lit_tint);
                    }
                    if let Some(ref l2) = inst.l2 {
                        blit_sprite(&mut self.frame_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, needle_rad, 0.0, 0.0, clip);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l2, inst.cx, inst.cy, inst.scale, needle_rad, 0.0, 0.0, clip, lit_tint);
                    }
                    if let Some(ref l3) = inst.l3 {
                        blit_sprite(&mut self.frame_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, l3, inst.cx, inst.cy, inst.scale, 0.0, 0.0, 0.0, None, lit_tint);
                    }
                }
                AnimRole::RadioNavCom1 => {
                    // Exact 2-window layout matching Panel_Preview.png (left COM1, right NAV1, zero clipping!)
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(200.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(50.0);
                    let ty = (inst.cy - bh * 0.28) as i32;
                    let c1 = format!("{}0", format_freq_10khz(com1_hz, "119.90"));
                    let n1 = format_freq_10khz(nav1_hz, "116.80");
                    let lx = (inst.cx - bw * 0.36) as i32;
                    let rx = (inst.cx + bw * 0.14) as i32;
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        draw_text_5x7(buf, w, h, lx, ty, &c1, 1, [255, 130, 35, 255]);
                        draw_text_5x7(buf, w, h, rx, ty, &n1, 1, [255, 130, 35, 255]);
                    }
                }
                AnimRole::RadioNavCom2 => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(200.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(50.0);
                    let ty = (inst.cy - bh * 0.28) as i32;
                    let c2 = format!("{}0", format_freq_10khz(com2_hz, "120.40"));
                    let n2 = format_freq_10khz(nav2_hz, "113.40");
                    let lx = (inst.cx - bw * 0.36) as i32;
                    let rx = (inst.cx + bw * 0.14) as i32;
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        draw_text_5x7(buf, w, h, lx, ty, &c2, 1, [255, 130, 35, 255]);
                        draw_text_5x7(buf, w, h, rx, ty, &n2, 1, [255, 130, 35, 255]);
                    }
                }
                AnimRole::RadioAdf => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(110.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(40.0);
                    let tx = (inst.cx - bw * 0.12) as i32;
                    let ty = (inst.cy - bh * 0.22) as i32;
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        draw_text_5x7(buf, w, h, tx, ty, "210", 1, [255, 135, 35, 255]);
                    }
                }
                AnimRole::RadioXpdr => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(180.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(40.0);
                    let tx = (inst.cx - bw * 0.16) as i32;
                    let ty = (inst.cy - bh * 0.22) as i32;
                    let code_num = if xpdr_code >= 1.0 { xpdr_code.round() as u16 } else { 1200 };
                    let xpdr_mode = dr.get("sim/cockpit/radios/transponder_mode").round() as u8;
                    let xpdr_ident = dr.get("sim/cockpit/radios/transponder_id") > 0.5;
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        render_transponder_3d(buf, w, h, tx, ty, code_num, xpdr_mode, xpdr_ident);
                    }
                }
                AnimRole::AutopilotDisp => {
                    let is_alt = inst.stem.contains("alt");
                    let val = if is_alt {
                        let mcp_alt = dr.get("sim/cockpit2/autopilot/altitude_dial_ft");
                        let a = if mcp_alt > 1.0 { mcp_alt.round() as i32 } else { 3500 };
                        format!("{:04}", a.clamp(0, 99999))
                    } else {
                        format!("{:03}", ((hdg_bug_deg.rem_euclid(360.0)).round() as i32) % 360)
                    };
                    let half_w = (val.len() as f32 * 3.0 * inst.scale) as i32;
                    let tx = inst.cx as i32 - half_w;
                    let ty = (inst.cy - 3.5) as i32;
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        draw_text_5x7(buf, w, h, tx, ty, &val, 1, [255, 145, 45, 255]);
                    }
                }
                AnimRole::EfisMap => {
                    // Authentic 1:1 X-Plane 10 EFIS Moving Map MFD (`map_s_BC/GA/HM`):
                    // Dark CRT screen, concentric range rings, live heading readout, cyan airports, FMS route & TCAS!
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(180.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(180.0);
                    let pad = 6.0 * inst.scale;
                    let sx = (inst.cx - bw * 0.5 + pad) as i32;
                    let sy = (inst.cy - bh * 0.5 + pad) as i32;
                    let sw = (bw - pad * 2.0).max(24.0) as i32;
                    let sh = (bh - pad * 2.0).max(24.0) as i32;
                    let ac_x = inst.cx;
                    let ac_y = inst.cy + sh as f32 * 0.22;
                    let ring_r = (sw.min(sh) as f32 * 0.44).max(16.0);
                    let hdg_str = format!("HDG {:03}", ((hdg_deg.rem_euclid(360.0)).round() as i32) % 360);
                    let rng_str = format!("{:.0}NM", self.nd_overlay.range_nm.max(10.0));
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        fill_rect(buf, w, h, sx, sy, sw, sh, [5, 10, 16, 255]);
                        // Outer & inner cyan/green range arcs
                        draw_arc(buf, w, h, ac_x, ac_y, ring_r, -165.0, -15.0, [195, 225, 210, 255]);
                        draw_arc(buf, w, h, ac_x, ac_y, ring_r * 0.55, -160.0, -20.0, [75, 175, 115, 255]);
                        // Aircraft white triangle symbol
                        draw_line(buf, w, h, ac_x, ac_y - 6.0, ac_x - 5.0, ac_y + 5.0, [245, 245, 245, 255]);
                        draw_line(buf, w, h, ac_x, ac_y - 6.0, ac_x + 5.0, ac_y + 5.0, [245, 245, 245, 255]);
                        draw_line(buf, w, h, ac_x - 5.0, ac_y + 5.0, ac_x + 5.0, ac_y + 5.0, [245, 245, 245, 255]);
                        // Active route & TCAS overlay (with default KSEA->SEA->PAE route when none loaded)
                        if self.nd_overlay.route_pts_nm.is_empty() {
                            let p0 = (ac_x, ac_y);
                            let p1 = (ac_x - ring_r * 0.14, ac_y - ring_r * 0.48);
                            let p2 = (ac_x + ring_r * 0.22, ac_y - ring_r * 0.88);
                            draw_line(buf, w, h, p0.0, p0.1, p1.0, p1.1, [245, 70, 235, 255]);
                            draw_line(buf, w, h, p1.0, p1.1, p2.0, p2.1, [245, 70, 235, 255]);
                            fill_rect(buf, w, h, p1.0 as i32 - 2, p1.1 as i32 - 2, 5, 5, [70, 235, 255, 255]);
                            fill_rect(buf, w, h, p2.0 as i32 - 2, p2.1 as i32 - 2, 5, 5, [70, 235, 255, 255]);
                            draw_text_5x7(buf, w, h, p1.0 as i32 + 5, p1.1 as i32 - 3, "SEA", 1, [70, 235, 255, 255]);
                            draw_text_5x7(buf, w, h, p2.0 as i32 + 5, p2.1 as i32 - 3, "PAE", 1, [70, 235, 255, 255]);
                        } else {
                            draw_nd_route_and_tcas(
                                buf,
                                w,
                                h,
                                ac_x,
                                ac_y,
                                ring_r,
                                &self.nd_overlay,
                                Some((sx + 2, sy + 2, sx + sw - 2, sy + sh - 2)),
                            );
                        }
                        draw_text_5x7(buf, w, h, sx + 5, sy + 4, &hdg_str, 1, [70, 255, 115, 255]);
                        draw_text_5x7(buf, w, h, sx + sw - 32, sy + 4, &rng_str, 1, [80, 225, 255, 255]);
                        draw_text_5x7(buf, w, h, sx + 5, sy + sh - 11, "KSEA", 1, [80, 225, 255, 255]);
                        draw_text_5x7(buf, w, h, sx + sw - 30, sy + sh - 11, "MAP", 1, [70, 255, 115, 255]);
                    }
                }
                AnimRole::Garmin430 | AnimRole::Garmin430Screen => {
                    // Authentic 1:1 X-Plane 10 4-page Garmin GNS 430/530 live cockpit display!
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(200.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(100.0);
                    let (sx, sy, sw, sh, is_unit2) = if inst.role == AnimRole::Garmin430Screen {
                        let u2 = garmin_screen_idx >= 1;
                        garmin_screen_idx = garmin_screen_idx.saturating_add(1);
                        ((inst.cx - bw * 0.48) as i32, (inst.cy - bh * 0.48) as i32, (bw * 0.96) as i32, (bh * 0.96) as i32, u2)
                    } else {
                        let u2 = garmin_bezel_idx >= 1;
                        garmin_bezel_idx = garmin_bezel_idx.saturating_add(1);
                        ((inst.cx - bw * 0.25) as i32, (inst.cy - bh * 0.36) as i32, (bw * 0.62) as i32, (bh * 0.60) as i32, u2)
                    };
                    let (c_act, c_stb, n_act, n_stb, cdi_is_gps, g430_page, range_nm, tune_nav, obs_mode, proc_idx) = if is_unit2 {
                        let c2_stby = dr.get("sim/cockpit2/radios/actuators/com2_standby_frequency_hz");
                        let n2_stby = dr.get("sim/cockpit2/radios/actuators/nav2_standby_frequency_hz");
                        let p2_raw = dr.get("openxplane/g430n2/page");
                        let p2 = if p2_raw > 0.0 || dr.get("openxplane/g430n2/active") > 0.5 {
                            (p2_raw.round() as i32).rem_euclid(8) as u8
                        } else {
                            (dr.get("openxplane/g430/page").round() as i32).rem_euclid(8) as u8
                        };
                        let r2 = dr.get("openxplane/g430n2/range_nm").clamp(2.0, 100.0);
                        let cdi2 = dr.get("openxplane/g430n2/cdi_gps");
                        (
                            if com2_hz > 1000.0 { com2_hz } else { 12040.0 },
                            if c2_stby > 1000.0 { c2_stby } else { 12800.0 },
                            if nav2_hz > 1000.0 { nav2_hz } else { 11340.0 },
                            if n2_stby > 1000.0 { n2_stby } else { 11720.0 },
                            cdi2 >= 0.5 || dr.get("openxplane/g430n2/active") < 0.5,
                            p2,
                            if r2 < 2.0 { 10.0 } else { r2 },
                            dr.get("openxplane/g430n2/tune_nav") > 0.5,
                            dr.get("openxplane/g430n2/obs") > 0.5,
                            dr.get("openxplane/g430n2/proc_idx").round().max(0.0) as usize,
                        )
                    } else {
                        let com1_stby = dr.get("sim/cockpit2/radios/actuators/com1_standby_frequency_hz");
                        let nav1_stby = dr.get("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz");
                        let cdi_is_gps = dr.get("sim/cockpit2/radios/actuators/HSI_source_select_pilot") >= 1.5
                            || dr.get("sim/cockpit2/radios/actuators/HSI_source_select_pilot") == 0.0;
                        let p1_raw = if dr.get("openxplane/g430n1/active") > 0.5 {
                            dr.get("openxplane/g430n1/page")
                        } else {
                            dr.get("openxplane/g430/page")
                        };
                        let g430_page = (p1_raw.round() as i32).rem_euclid(8) as u8;
                        let r1 = if dr.get("openxplane/g430n1/range_nm") >= 2.0 {
                            dr.get("openxplane/g430n1/range_nm")
                        } else {
                            dr.get("openxplane/g430/range_nm")
                        }
                        .clamp(2.0, 100.0);
                        (
                            com1_hz,
                            if com1_stby > 1000.0 { com1_stby } else { 12170.0 },
                            nav1_hz,
                            if nav1_stby > 1000.0 { nav1_stby } else { 11680.0 },
                            cdi_is_gps,
                            g430_page,
                            if r1 < 2.0 { 10.0 } else { r1 },
                            dr.get("openxplane/g430n1/tune_nav") > 0.5,
                            dr.get("openxplane/g430n1/obs") > 0.5,
                            dr.get("openxplane/g430n1/proc_idx").round().max(0.0) as usize,
                        )
                    };
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        render_garmin_430_screen_ext(
                            buf,
                            w,
                            h,
                            sx,
                            sy,
                            sw,
                            sh,
                            c_act,
                            c_stb,
                            n_act,
                            n_stb,
                            hdg_deg,
                            ias,
                            nav1_hdef,
                            cdi_is_gps,
                            g430_page,
                            range_nm,
                            &self.nd_overlay,
                            tune_nav,
                            obs_mode,
                            proc_idx,
                        );
                    }
                }
                AnimRole::FmsCdu => {
                    let bw = inst.base.as_ref().map(|b| b.w as f32 * inst.scale).unwrap_or(180.0);
                    let bh = inst.base.as_ref().map(|b| b.h as f32 * inst.scale).unwrap_or(140.0);
                    let sx = (inst.cx - bw * 0.40) as i32;
                    let sy = (inst.cy - bh * 0.42) as i32;
                    let spd_alt = format!("IAS {:03} ALT {:04}", ias.max(0.0).round() as i32, (alt_ft.max(0.0) / 10.0).round() as i32 * 10);
                    let eng_line = format!(
                        "N1 {:02} N2 {:02} E{:03}",
                        n1_pct.clamp(0.0, 110.0).round() as i32,
                        n2_pct.clamp(0.0, 110.0).round() as i32,
                        egt_c.clamp(0.0, 999.0).round() as i32
                    );
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        fill_rect(buf, w, h, sx, sy, (bw * 0.80) as i32, (bh * 0.56) as i32, [8, 12, 16, 255]);
                        draw_text_5x7(buf, w, h, sx + 4, sy + 4, "ACT RTE 1", 1, [235, 240, 245, 255]);
                        draw_text_5x7(buf, w, h, sx + 4, sy + 15, "KSEA - KPDX", 1, [245, 70, 235, 255]);
                        draw_text_5x7(buf, w, h, sx + 4, sy + 26, &spd_alt, 1, [70, 245, 115, 255]);
                        draw_text_5x7(buf, w, h, sx + 4, sy + 37, &eng_line, 1, [70, 235, 255, 255]);
                    }
                }
                AnimRole::EfisAirspeed => {
                    let ias_str = format!("{:03}", ias.max(0.0).round() as i32);
                    let tx = (inst.cx - 12.0 * inst.scale) as i32;
                    let ty = (inst.cy - 4.0) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, &ias_str, 1, [240, 255, 240, 255]);
                    draw_text_5x7(&mut self.frame_lit_rgba, w, h, tx, ty, &ias_str, 1, [240, 255, 240, 255]);
                }
                AnimRole::EfisAltitude => {
                    let alt_str = format!("{:05}", alt_ft.max(0.0).round() as i32);
                    let tx = (inst.cx - 18.0 * inst.scale) as i32;
                    let ty = (inst.cy - 4.0) as i32;
                    draw_text_5x7(&mut self.frame_rgba, w, h, tx, ty, &alt_str, 1, [240, 255, 240, 255]);
                    draw_text_5x7(&mut self.frame_lit_rgba, w, h, tx, ty, &alt_str, 1, [240, 255, 240, 255]);
                }
                AnimRole::GenLed => {
                    if let Some(ref sheet) = inst.l1 {
                        let raw_val = dr.get(&inst.dataref);
                        let val = if raw_val.abs() < 1e-4 {
                            default_panel_dataref(&inst.dataref)
                        } else {
                            raw_val
                        };
                        let text = format_led_value(val, inst.digits, inst.decimals);
                        blit_led_glyphs(&mut self.frame_rgba, w, h, sheet, inst.cx, inst.cy, inst.scale, &text);
                        blit_led_glyphs(&mut self.frame_lit_rgba, w, h, sheet, inst.cx, inst.cy, inst.scale, &text);
                    }
                }
                AnimRole::GenNeedle => {
                    if let Some(ref needle) = inst.l1 {
                        let raw_val = dr.get(&inst.dataref);
                        let val = if raw_val.abs() < 1e-4 && !inst.dataref.is_empty() {
                            default_panel_dataref(&inst.dataref)
                        } else {
                            raw_val
                        };
                        let ang_rad = interp_keyframes(&inst.keyframes, val).to_radians();
                        blit_sprite(&mut self.frame_rgba, w, h, needle, inst.cx, inst.cy, inst.scale, ang_rad, 0.0, 0.0, None);
                        blit_sprite_tinted(&mut self.frame_lit_rgba, w, h, needle, inst.cx, inst.cy, inst.scale, ang_rad, 0.0, 0.0, None, lit_tint);
                    }
                }
                AnimRole::GenRotary => {
                    if let Some(ref sheet) = inst.l1 {
                        let raw_val = dr.get(&inst.dataref);
                        let val = if raw_val.abs() < 1e-4 && !inst.dataref.is_empty() {
                            default_panel_dataref(&inst.dataref)
                        } else {
                            raw_val
                        };
                        let num_frames = if inst.keyframes.len() >= 2 {
                            inst.keyframes.len()
                        } else if sheet.h > 0 && sheet.w >= sheet.h * 2 {
                            ((sheet.w as f32 / sheet.h as f32).round() as usize).clamp(2, 16)
                        } else {
                            2
                        };
                        let idx_f = if !inst.keyframes.is_empty() {
                            interp_keyframes(&inst.keyframes, val)
                        } else {
                            val
                        };
                        let frame_idx = (idx_f.round() as isize).clamp(0, (num_frames - 1) as isize) as usize;
                        blit_rotary_frame(&mut self.frame_rgba, w, h, sheet, inst.cx, inst.cy, inst.scale, frame_idx, num_frames);
                        blit_rotary_frame(&mut self.frame_lit_rgba, w, h, sheet, inst.cx, inst.cy, inst.scale, frame_idx, num_frames);
                    }
                }
                AnimRole::Static => {}
            }
        }

        // Live FMS/Airway magenta route, TCAS traffic, PFD attitude/IAS/ALT & Upper EICAS N1%/EGT
        // on study-level 2048x2048 glass flight decks (e.g. Zibo 737-800X)
        if self.animated.is_empty() && w == 2048 && h == 2048 {
            let n1_l = dr.get("sim/flightmodel/engine/ENGN_N1_[0]").max(
                dr.get("sim/cockpit2/engine/indicators/N1_percent[0]"),
            );
            let n1_r = dr.get("sim/flightmodel/engine/ENGN_N1_[1]").max(
                dr.get("sim/cockpit2/engine/indicators/N1_percent[1]"),
            );
            let egt_l = dr.get("sim/cockpit2/engine/indicators/EGT_deg_C[0]").max(420.0);
            let egt_r = dr.get("sim/cockpit2/engine/indicators/EGT_deg_C[1]").max(420.0);
            let mcp_ias = dr.get("sim/cockpit2/autopilot/airspeed_dial_kts_mach").max(100.0);
            let mcp_alt = dr.get("sim/cockpit2/autopilot/altitude_dial_ft").max(1000.0);
            let com1_hz = dr.get("sim/cockpit/radios/com1_freq_hz").max(11800.0);
            let nav1_hz = dr.get("sim/cockpit/radios/nav1_freq_hz").max(10800.0);
            let xpdr = dr.get("sim/cockpit/radios/transponder_code").max(1200.0);
            for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                draw_zibo_live_pfd_and_eicas(
                    buf,
                    w,
                    h,
                    pitch_deg,
                    roll_deg,
                    ias,
                    alt_ft,
                    vsi_fpm,
                    hdg_deg,
                    fd_pitch_deg,
                    n1_l,
                    n1_r,
                    egt_l,
                    egt_r,
                );
                draw_zibo_live_mcp_and_radios(
                    buf,
                    w,
                    h,
                    mcp_ias,
                    hdg_bug_deg,
                    mcp_alt,
                    com1_hz,
                    nav1_hz,
                    xpdr,
                );
                draw_zibo_live_fmc_cdu(buf, w, h, &self.nd_overlay, ias, alt_ft);
            }
            if !self.nd_overlay.route_pts_nm.is_empty() || !self.nd_overlay.traffic_nm.is_empty() {
                for (ac_y, min_y, max_y) in [(1945.0_f32, 1555_i32, 2005_i32), (1435.0_f32, 1045_i32, 1495_i32)] {
                    for buf in [&mut self.frame_rgba, &mut self.frame_lit_rgba] {
                        draw_nd_route_and_tcas(
                            buf,
                            w,
                            h,
                            771.0,
                            ac_y,
                            320.0,
                            &self.nd_overlay,
                            Some((535, min_y, 1005, max_y)),
                        );
                    }
                }
            }
        }

        // Live instrument brightness dimming for plugin-preview study-level glass panels (e.g. Zibo 737-800X)
        if self.animated.is_empty() && brightness < 0.98 {
            let scale = brightness.clamp(0.15, 1.0);
            for px in self.frame_lit_rgba.chunks_exact_mut(4) {
                px[0] = ((px[0] as f32) * scale) as u8;
                px[1] = ((px[1] as f32) * scale) as u8;
                px[2] = ((px[2] as f32) * scale) as u8;
            }
        }

        let extent = wgpu::Extent3d {
            width: self.width,
            height: self.height,
            depth_or_array_layers: 1,
        };
        let layout = wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * self.width),
            rows_per_image: Some(self.height),
        };
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.frame_rgba,
            layout,
            extent,
        );
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &self.lit_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.frame_lit_rgba,
            layout,
            extent,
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

fn show_condition_passes(c: &PanelShowCondition) -> bool {
    // Unnamed array indices (e.g. `SHOW_GREATER 0.0 [0]` in Boeing 747-400 Upper EICAS)
    // have no dataref path and must remain visible by default.
    if c.dataref.is_empty() || c.dataref.starts_with('[') {
        return true;
    }
    c.is_satisfied(default_panel_dataref(&c.dataref))
}

fn default_panel_dataref(dr: &str) -> f32 {
    let l = dr.to_ascii_lowercase();
    if l.contains("bus_volts") || l.contains("battery_volts") {
        28.0
    } else if l.contains("avionics_on")
        || l.contains("battery_on")
        || l.contains("dc_bus")
        || l.contains("ac_bus")
        || l.contains("power_on")
        || l.contains("irs_aligned")
        || l.contains("pfd_on")
        || l.contains("nd_on")
        || l.contains("eicas")
        || l.contains("elec")
        || l.contains("gen_on")
        || l.contains("engine_running")
    {
        1.0
    } else if l.contains("n1_percent") || l.contains("engn_n1") || l.contains("_n1") {
        68.5
    } else if l.contains("n2_percent") || l.contains("engn_n2") || l.contains("_n2") {
        81.0
    } else if l.contains("egt") {
        545.0
    } else if l.contains("epr") {
        1.42
    } else if l.contains("fuel_flow") || l.contains("_ff") {
        0.95
    } else if l.contains("oil_press") {
        48.0
    } else if l.contains("oil_temp") {
        78.0
    } else if l.contains("hyd") {
        3000.0
    } else if l.contains("airspeed") || l.contains("_ias") {
        145.0
    } else if l.contains("altitude") {
        430.0
    } else if l.contains("heading") || l.contains("mag_psi") {
        164.0
    } else if l.contains("tat") || l.contains("oat") {
        15.0
    } else if l.contains("hud_disable") || l.contains("hud_displ") || l.contains("hud_stow") {
        1.0
    } else {
        0.0
    }
}

fn is_skipped_generic_sheet(inst: &AcfPanelInstrument) -> bool {
    let k = inst.kind.to_ascii_lowercase();
    let img = inst.image.to_ascii_lowercase();
    // `gen_LED` with a valid dataref is now rendered via our real glyph-sheet slicer (`AnimRole::GenLed`)!
    if k == "gen_led" && !inst.dataref.is_empty() {
        return false;
    }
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
        || img.contains("font")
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
        "ins_turn" | "turn_ga" => Some("turn"),
        "ins_vor1_obs" => Some("vor_1_obs"),
        "ins_vor2_obs" => Some("vor_2_obs"),
        "ins_adf_conven1_ga" => Some("adf_conven1_ga"),
        "eng_rnd_prp" => Some("engine_rpm_prop"),
        "eng_rnd_ff" => Some("engine_ff"),
        "eng_rnd_egt" => Some("engine_egt"),
        "eng_rnd_oilt" => Some("engine_oilt"),
        "eng_rnd_oilp" => Some("engine_oilp"),
        "ins_fuel_round_twin_ga" => Some("fuel_round_twin_ga"),
        "ins_suction" => Some("suction_ga"),
        "sqr_bat_amp" => Some("sqr_batt_amps"),
        "rad_gps_430" => Some("garmin_430"),
        "rad_gps_430_screen" => Some("garmin_430_screen"),
        "rad_gps_530" => Some("garmin_530"),
        "rad_gps_530_screen" => Some("garmin_530_screen"),
        "rad_fms" => Some("fms"),
        "rad_transponder_ga" => Some("transponder_ga"),
        "rad_transponder_bc" => Some("transponder_bc"),
        "rad_transponder_hm" => Some("transponder_hm"),
        "rad_transponder_hm3" => Some("transponder_hm3"),
        "rad_transponder_hms" => Some("transponder_hms"),
        "efis_hdg_disp" => Some("efis_disp_hdg"),
        "efis_alt_disp" => Some("efis_disp_alt"),
        "efis_spd_disp" => Some("efis_disp_spd"),
        "efis_vvi_disp" => Some("efis_disp_vvi"),
        "efis_map_s_bc" => Some("map_s_bc"),
        "efis_map_s_ga" => Some("map_s_ga"),
        "efis_map_s_hm" => Some("map_s_hm"),
        "horiz_gls_bc" => Some("horizon_glass_bc"),
        "horiz_gls_ga" => Some("horizon_glass_ga"),
        "horiz_gls_hm" => Some("horizon_glass_hm"),
        "horiz_elec_flag" => Some("horizon_ga_elec_flag"),
        "horiz_elec_flag_adj" => Some("horizon_ga_elec_flag_adj"),
        "horiz_vac_flag" => Some("horizon_ga_vac_flag"),
        "horiz_vac_flag_adj" => Some("horizon_ga_vac_flag_adj"),
        "horiz_small" => Some("horizon_small"),
        "horiz_small_adj" => Some("horizon_small_adj"),
        "ins_hsi_gls_bc" => Some("hsi_glass_bc"),
        "ins_hsi_gls_ga" => Some("hsi_glass_ga"),
        "ins_hsi_gls_hm" => Some("hsi_glass_hm"),
        "ott_hdg_ann" => Some("ott_ann_hdg"),
        "ott_alt_ann" => Some("ott_ann_alt"),
        "ott_loc_ann" => Some("ott_ann_loc"),
        "ott_bac_ann" => Some("ott_ann_bc"),
        "ott_vvi_ann" => Some("ott_ann_vvi"),
        "ott_gls_ann" => Some("ott_ann_gs"),
        "ott_fms_ann" => Some("ott_ann_loc"),
        "ann_fuel_quant" => Some("ann_fuel_quantity"),
        "ann_fuel_press_lo" => Some("ann_fuel_press"),
        "ann_oil_press_lo" => Some("ann_oil_press"),
        "ann_oil_temp_hi" => Some("ann_oil_temp"),
        "ann_generator_off" => Some("ann_generator"),
        "ann_inverter_off" => Some("ann_inverter"),
        "ann_auto_ignit_on" => Some("ann_auto_ignit"),
        "ins_fuel_round_tape" => Some("fuel_round_tape"),
        "ins_chrono_ga" => Some("chrono_ga"),
        "ins_chrono_bc" => Some("chrono_bc"),
        "ins_thermo_dig" | "ins_atmo_temp_dig" => Some("thermo_digital"),
        "compass_ga" => Some("compass_ga"),
        "efis_horizon" => Some("el_horizon"),
        "efis_airspeed" => Some("el_airspeed"),
        "efis_altitude" => Some("el_altitude"),
        "efis_vvi_vert" => Some("el_vvi_vert"),
        "efis_hsi_semi_circle" => Some("el_hsi_semi_circle"),
        "efis_hsi_fullround" => Some("el_hsi_full_circle"),
        "efis_flap" => Some("el_flap"),
        "efis_gear" => Some("el_gear"),
        "efis_glideslope" => Some("el_glideslope"),
        _ => None,
    };
    if let Some(a) = alias {
        candidates.push(a.to_string());
    }
    // Universal X-Plane 10 Plane Maker naming rules (`*_nodig`, `eng_rnd_* -> engine_*`, `vvi{2,3,5,6}k_*`, `rad_*`, `efis_*`)
    if let Some(rest) = kind_clean.strip_prefix("eng_rnd_") {
        candidates.push(format!("engine_{rest}"));
    }
    if let Some(stripped) = kind_clean.strip_suffix("_nodig") {
        candidates.push(stripped.to_string());
    }
    for (short_p, full_p) in [
        ("vvi2k_", "vvi_2000_"),
        ("vvi3k_", "vvi_3000_"),
        ("vvi5k_", "vvi_5000_"),
        ("vvi6k_", "vvi_6000_"),
    ] {
        if let Some(rest) = kind_clean.strip_prefix(short_p) {
            candidates.push(format!("{full_p}{rest}"));
        }
    }
    if let Some(rest) = kind_clean.strip_prefix("rad_") {
        candidates.push(rest.to_string());
    }
    if kind_clean == "ins_turn" || kind_clean == "turn_ga" {
        candidates.push("turn_slip_ga".to_string());
    }
    if kind_clean == "ins_adf_conven1_ga" {
        candidates.push("adf_1_ga".to_string());
    }
    if let Some(rest) = kind_clean.strip_prefix("efis_") {
        candidates.push(format!("el_{rest}"));
        candidates.push(rest.to_string());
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
    if k == "gen_led" || k == "gen_rolling" {
        AnimRole::GenLed
    } else if k == "gen_rotary" || k == "gen_annun" || k == "gen_annunc" {
        AnimRole::GenRotary
    } else if k == "gen_needle" {
        AnimRole::GenNeedle
    } else if k.contains("efis_horizon")
        || k.starts_with("horiz_gls")
        || s == "el_horizon"
        || s.starts_with("horizon_glass")
        || s.contains("orbiter_horz")
    {
        AnimRole::EfisHorizon
    } else if k.contains("efis_map_s") || s.starts_with("map_s_") {
        AnimRole::EfisMap
    } else if k.contains("efis_hsi")
        || s.contains("el_hsi")
        || k.contains("hsi_gls")
        || s.contains("hsi_glass")
        || s.contains("orbiter_vert")
    {
        AnimRole::EfisHsi
    } else if k == "efis_airspeed" || s == "el_airspeed" {
        AnimRole::EfisAirspeed
    } else if k == "efis_altitude" || s == "el_altitude" {
        AnimRole::EfisAltitude
    } else if k == "rad_gps_430_screen"
        || k == "rad_gps_530_screen"
        || s == "garmin_430_screen"
        || s == "garmin_530_screen"
    {
        AnimRole::Garmin430Screen
    } else if s.contains("garmin_430")
        || s.contains("garmin_530")
        || k.contains("garmin_430")
        || k.contains("garmin_530")
        || k.contains("gps_430")
        || k.contains("gps_530")
    {
        AnimRole::Garmin430
    } else if k == "rad_fms" || s == "fms" {
        AnimRole::FmsCdu
    } else if k.contains("audiopanel") || s.contains("audiopanel") || k.contains("markers") {
        AnimRole::RadioAudio
    } else if s.contains("navcom1") || k.contains("navcom1") {
        AnimRole::RadioNavCom1
    } else if s.contains("navcom2") || k.contains("navcom2") {
        AnimRole::RadioNavCom2
    } else if k == "rad_adf1_ga" || s == "rad_adf1_ga" {
        AnimRole::RadioAdf
    } else if s.contains("transponder") || k.contains("transponder") {
        AnimRole::RadioXpdr
    } else if k == "efis_hdg_disp"
        || k == "efis_alt_disp"
        || k == "efis_spd_disp"
        || k == "efis_vvi_disp"
        || k.contains("seldisp")
        || s.starts_with("efis_disp_")
    {
        AnimRole::AutopilotDisp
    } else if k.contains("chrono") || s.contains("chrono") {
        AnimRole::Clock
    } else if k.contains("thermo") || s.contains("thermo") {
        AnimRole::Thermo
    } else if k == "compass_ga" || s.starts_with("compass_") {
        AnimRole::Compass
    } else if k == "ins_tailnum" {
        AnimRole::TailNum
    } else if k == "ins_hobbs" {
        AnimRole::Hobbs
    } else if k.contains("asi") || s.starts_with("asi_") {
        AnimRole::Airspeed
    } else if k.contains("horiz") || s.contains("horizon") {
        AnimRole::Attitude
    } else if k.starts_with("alt_") || s.starts_with("alt_") {
        AnimRole::Altimeter
    } else if k.contains("vvi") || s.contains("vvi") {
        AnimRole::Vsi
    } else if k == "ins_dg" || s == "dg" || s.starts_with("dg_") || k.contains("hsi") {
        AnimRole::Heading
    } else if k.contains("turn") || s == "turn" || s.contains("turn_slip") || s == "needle" {
        AnimRole::TurnCoord
    } else if k.contains("rpm") || k == "eng_rnd_prp" {
        AnimRole::Rpm
    } else if k == "ins_fuel_round_twin_ga" || s.contains("fuel_round_twin") {
        AnimRole::TwinFuel
    } else if k.starts_with("eng_rnd_")
        || k == "ins_suction"
        || k == "sqr_bat_amp"
        || s.starts_with("suction")
        || s.starts_with("sqr_batt")
    {
        AnimRole::SmallEngineGauge
    } else if k.contains("vor") || s.starts_with("vor_") {
        AnimRole::VorObs
    } else if k.contains("adf") && !k.starts_with("rad_") || s.starts_with("adf_") || s.starts_with("rmi_") {
        AnimRole::Adf
    } else {
        AnimRole::Static
    }
}

/// Read an X-Plane 10 companion `<stem>.txt` file beside `png_path` to extract its first
/// `(p0, p1)` numeric pair — `(pivot_x, pivot_y)` for needle gauges or `(pendulum_len, ball_y)` for Turn Coordinator.
fn parse_instrument_txt(png_path: &Path) -> Option<(f32, f32)> {
    let txt_path = png_path.with_extension("txt");
    let text = std::fs::read_to_string(&txt_path).ok()?;
    let mut seen_version = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let low = line.to_ascii_lowercase();
        if !seen_version {
            if low.contains("version") {
                seen_version = true;
            }
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(a), Some(b)) = (parts.next(), parts.next()) {
            if let (Ok(v0), Ok(v1)) = (a.parse::<f32>(), b.parse::<f32>()) {
                return Some((v0, v1));
            }
        }
    }
    None
}

/// Map an X-Plane 10 instrument kind/stem to its Plane Maker `P acf/_cus_rnd_*` slot (`0..49`).
fn gauge_limit_slot(kind: &str, stem: &str, role: AnimRole) -> Option<u8> {
    let k = kind.to_ascii_lowercase();
    let s = stem.to_ascii_lowercase();
    match role {
        AnimRole::Airspeed => Some(0),
        AnimRole::Vsi => Some(2),
        AnimRole::Rpm => Some(4),
        AnimRole::SmallEngineGauge => {
            if k.contains("_n1") || s.contains("_n1") {
                Some(5)
            } else if k.contains("_n2") || s.contains("_n2") {
                Some(6)
            } else if k.contains("_mp") || k.contains("manp") || s.contains("manp") {
                Some(7)
            } else if k.contains("_epr") || s.contains("_epr") {
                Some(8)
            } else if k.contains("_trq") || s.contains("_trq") {
                Some(9)
            } else if k.ends_with("_ff") || s.contains("engine_ff") {
                Some(10)
            } else if k.contains("_itt") || s.contains("_itt") {
                Some(11)
            } else if k.contains("_egt") || s.contains("_egt") {
                Some(12)
            } else if k.contains("_cht") || s.contains("_cht") {
                Some(13)
            } else if k.contains("oilp") || s.contains("oilp") {
                Some(14)
            } else if k.contains("oilt") || s.contains("oilt") {
                Some(15)
            } else if k.contains("amp") || s.contains("amp") {
                Some(24)
            } else if k.contains("volt") || s.contains("volt") {
                Some(25)
            } else if k.contains("suct") || s.contains("suct") || k.contains("vac") {
                Some(26)
            } else if k.contains("hyd") || s.contains("hyd") {
                Some(27)
            } else if k.contains("aoa") || s.contains("aoa") {
                Some(28)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Read the live engineering value for an X-Plane 10 custom round-gauge slot (`P acf/_cus_rnd_*`).
fn read_gauge_value(
    slot: Option<u8>,
    dr: &DataRefStore,
    rpm: f32,
    n1_pct: f32,
    n2_pct: f32,
    egt_c: f32,
) -> f32 {
    let running_rat = (rpm / 2400.0).clamp(0.0, 1.0);
    let eng_running = rpm > 200.0 || n1_pct > 10.0;
    match slot {
        Some(4) => if rpm > 50.0 { rpm } else { 1000.0 },
        Some(5) => if n1_pct > 1.0 { n1_pct } else { 65.0 },
        Some(6) => if n2_pct > 1.0 { n2_pct } else { 78.0 },
        Some(7) => {
            let v = dr.get("sim/cockpit2/engine/indicators/MPR_in_hg[0]");
            if v > 1.0 { v } else { 18.0 + running_rat * 10.0 }
        }
        Some(8) => {
            let v = dr.get("sim/cockpit2/engine/indicators/EPR_ratio[0]");
            if v > 0.5 { v } else { 1.35 }
        }
        Some(9) => {
            let v = dr.get("sim/cockpit2/engine/indicators/torque_n_mtr[0]");
            if v > 1.0 { v } else { 850.0 }
        }
        Some(10) => {
            // Fuel Flow (GPH for GA piston: ~0.008..0.025 kg/s -> ~4..14 GPH)
            let ff_kg_s = dr.get("sim/cockpit2/engine/indicators/fuel_flow_kg_sec[0]");
            if ff_kg_s > 0.0005 {
                ff_kg_s * 1320.0
            } else {
                5.5 + running_rat * 6.5
            }
        }
        Some(11) => {
            let v = dr.get("sim/cockpit2/engine/indicators/ITT_deg_C[0]");
            if v > 50.0 { v } else { 580.0 }
        }
        Some(12) => {
            // EGT in deg F (Cessna 172SP `acf/_EGT_is_C = 0`, 0..1550 F)
            if egt_c > 50.0 {
                egt_c * 1.8 + 32.0
            } else {
                920.0 + running_rat * 380.0
            }
        }
        Some(13) => {
            let v = dr.get("sim/cockpit2/engine/indicators/CHT_deg_C[0]");
            if v > 20.0 { v * 1.8 + 32.0 } else { 295.0 }
        }
        Some(14) => {
            // Oil Pressure PSI (normal green band: 50..85 PSI)
            let v = dr.get("sim/cockpit2/engine/indicators/oil_pressure_psi[0]");
            if v > 5.0 { v } else if eng_running { 58.0 + running_rat * 22.0 } else { 62.0 }
        }
        Some(15) => {
            // Oil Temp deg F (normal green band: 145..205 F)
            let v = dr.get("sim/cockpit2/engine/indicators/oil_temperature_deg_C[0]");
            if v > 20.0 { v * 1.8 + 32.0 } else { 165.0 + running_rat * 28.0 }
        }
        Some(24) => {
            // Battery Amps (-60..+60 A; slight positive charge when alternator active)
            let v = dr.get("sim/cockpit2/electrical/battery_amps[0]");
            if v.abs() > 0.2 { v } else { 4.0 }
        }
        Some(25) => {
            let v = dr.get("sim/cockpit2/electrical/battery_voltage_indicated_volts[0]");
            if v > 1.0 { v } else { 24.5 }
        }
        Some(26) => {
            // Vacuum / Suction inHg (normal green band: 4.5..5.5 inHg)
            let v = dr.get("sim/cockpit/misc/vacuum");
            if v > 0.5 { v } else { 4.95 }
        }
        Some(27) => 3.0,
        Some(28) => dr.get("sim/flightmodel/position/alpha"),
        _ => 0.5,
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
            let sx = dx * cos_r - dy * sin_r + scx - 0.5;
            let sy = dx * sin_r + dy * cos_r + scy - 0.5;
            let Some([sr, sg, sb, sa]) = sample_bilinear(src, sx, sy) else {
                continue;
            };
            let a = sa as u32;
            if a == 0 {
                continue;
            }
            let di = ((py as u32 * dst_w + px as u32) * 4) as usize;
            if a == 255 {
                dst[di] = sr;
                dst[di + 1] = sg;
                dst[di + 2] = sb;
                dst[di + 3] = 255;
            } else {
                let inv_a = 255 - a;
                dst[di] = ((sr as u32 * a + dst[di] as u32 * inv_a) / 255) as u8;
                dst[di + 1] = ((sg as u32 * a + dst[di + 1] as u32 * inv_a) / 255) as u8;
                dst[di + 2] = ((sb as u32 * a + dst[di + 2] as u32 * inv_a) / 255) as u8;
                dst[di + 3] = 255;
            }
        }
    }
}

fn sample_bilinear(src: &SpriteImage, sx: f32, sy: f32) -> Option<[u8; 4]> {
    if sx < -0.5 || sy < -0.5 || sx > src.w as f32 - 0.5 || sy > src.h as f32 - 0.5 {
        return None;
    }
    let x0 = (sx.floor() as i32).clamp(0, src.w as i32 - 1) as u32;
    let y0 = (sy.floor() as i32).clamp(0, src.h as i32 - 1) as u32;
    let x1 = (x0 + 1).min(src.w - 1);
    let y1 = (y0 + 1).min(src.h - 1);
    let fx = (sx - sx.floor()).clamp(0.0, 1.0);
    let fy = (sy - sy.floor()).clamp(0.0, 1.0);
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    let i00 = ((y0 * src.w + x0) * 4) as usize;
    let i10 = ((y0 * src.w + x1) * 4) as usize;
    let i01 = ((y1 * src.w + x0) * 4) as usize;
    let i11 = ((y1 * src.w + x1) * 4) as usize;
    let mut out = [0u8; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let v = src.rgba[i00 + c] as f32 * w00
            + src.rgba[i10 + c] as f32 * w10
            + src.rgba[i01 + c] as f32 * w01
            + src.rgba[i11 + c] as f32 * w11;
        *slot = v.round().clamp(0.0, 255.0) as u8;
    }
    Some(out)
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
            ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
            '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
            '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
            '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
            '>' => [0b10000, 0b01000, 0b00100, 0b00010, 0b00100, 0b01000, 0b10000],
            'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
            'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
            'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
            'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
            'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
            'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
            'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
            'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
            'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
            'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
            'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
            'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
            'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
            'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
            'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
            'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
            'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
            'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
            'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
            'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
            'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
            'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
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

#[derive(Clone, Copy)]
enum LitStyle {
    WarmAnalog,
    CrtScreen,
}

/// Convert a daylight instrument sprite into a realistic night emissive `_LIT` sprite:
/// - `WarmAnalog`: extracts bright dial markings/ticks (`luma > 105`) and tints them warm amber-red.
/// - `CrtScreen`: preserves saturated/bright CRT graphics while keeping dark bezels unlit.
fn tint_lit_sprite(src: &SpriteImage, style: LitStyle) -> SpriteImage {
    let mut out = vec![0u8; src.rgba.len()];
    for (dst_px, src_px) in out.chunks_exact_mut(4).zip(src.rgba.chunks_exact(4)) {
        let a = src_px[3];
        if a < 16 {
            continue;
        }
        let r = src_px[0] as u32;
        let g = src_px[1] as u32;
        let b = src_px[2] as u32;
        let luma = (r * 3 + g * 6 + b) / 10;
        match style {
            LitStyle::WarmAnalog => {
                if luma > 105 {
                    let boost = ((luma - 95).min(160) * 255) / 160;
                    dst_px[0] = ((boost * 255) / 255).min(255) as u8;
                    dst_px[1] = ((boost * 162) / 255).min(255) as u8;
                    dst_px[2] = ((boost * 88) / 255).min(255) as u8;
                    dst_px[3] = a;
                }
            }
            LitStyle::CrtScreen => {
                let max_c = r.max(g).max(b);
                if max_c > 55 {
                    dst_px[0] = ((r * 235) / 255) as u8;
                    dst_px[1] = ((g * 235) / 255) as u8;
                    dst_px[2] = ((b * 235) / 255) as u8;
                    dst_px[3] = a;
                }
            }
        }
    }
    SpriteImage {
        w: src.w,
        h: src.h,
        rgba: out,
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_sprite_tinted(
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
    tint: [u8; 3],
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
        for px in x0..=x1 {
            if let Some((ccx, ccy, cr)) = clip_circle {
                let dx_c = px as f32 - ccx;
                let dy_c = py as f32 - ccy;
                if dx_c * dx_c + dy_c * dy_c > cr * cr {
                    continue;
                }
            }
            let dx = (px as f32 - (cx + off_x)) * inv_scale;
            let dy = (py as f32 - (cy + off_y)) * inv_scale;
            let sx = (dx * cos_r - dy * sin_r + scx).round() as i32;
            let sy = (dx * sin_r + dy * cos_r + scy).round() as i32;
            if sx < 0 || sx >= src.w as i32 || sy < 0 || sy >= src.h as i32 {
                continue;
            }
            let si = ((sy as u32 * src.w + sx as u32) * 4) as usize;
            let a = src.rgba[si + 3] as u32;
            if a < 16 {
                continue;
            }
            let sr = src.rgba[si] as u32;
            let sg = src.rgba[si + 1] as u32;
            let sb = src.rgba[si + 2] as u32;
            if sr.max(sg).max(sb) < 55 {
                continue;
            }
            let tr = (sr * tint[0] as u32) / 255;
            let tg = (sg * tint[1] as u32) / 255;
            let tb = (sb * tint[2] as u32) / 255;
            let di = ((py as u32 * dst_w + px as u32) * 4) as usize;
            let inv_a = 255 - a;
            dst[di] = ((tr * a + dst[di] as u32 * inv_a) / 255) as u8;
            dst[di + 1] = ((tg * a + dst[di + 1] as u32 * inv_a) / 255) as u8;
            dst[di + 2] = ((tb * a + dst[di + 2] as u32 * inv_a) / 255) as u8;
            dst[di + 3] = 255;
        }
    }
}

fn format_freq_10khz(freq_10khz: f32, default_str: &str) -> String {
    if (10_000.0..=14_000.0).contains(&freq_10khz) {
        let v = freq_10khz.round() as i32;
        format!("{}.{:02}", v / 100, v % 100)
    } else {
        default_str.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rect(dst: &mut [u8], dst_w: u32, dst_h: u32, x: i32, y: i32, w: i32, h: i32, col: [u8; 4]) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(dst_w as i32);
    let y1 = (y + h).min(dst_h as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            let i = ((py as u32 * dst_w + px as u32) * 4) as usize;
            dst[i..i + 4].copy_from_slice(&col);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_line(dst: &mut [u8], dst_w: u32, dst_h: u32, x0: f32, y0: f32, x1: f32, y1: f32, col: [u8; 4]) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).ceil().max(1.0) as i32;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let px = (x0 + dx * t).round() as i32;
        let py = (y0 + dy * t).round() as i32;
        if px >= 0 && px < dst_w as i32 && py >= 0 && py < dst_h as i32 {
            let i = ((py as u32 * dst_w + px as u32) * 4) as usize;
            dst[i..i + 4].copy_from_slice(&col);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_arc(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    col: [u8; 4],
) {
    let steps = ((end_deg - start_deg).abs() * 1.5).ceil().max(16.0) as i32;
    for s in 0..=steps {
        let deg = start_deg + (end_deg - start_deg) * (s as f32 / steps as f32);
        let (sa, ca) = deg.to_radians().sin_cos();
        let px = (cx + ca * radius).round() as i32;
        let py = (cy + sa * radius).round() as i32;
        if px >= 0 && px < dst_w as i32 && py >= 0 && py < dst_h as i32 {
            let i = ((py as u32 * dst_w + px as u32) * 4) as usize;
            dst[i..i + 4].copy_from_slice(&col);
        }
    }
}

fn format_led_value(val: f32, digits: u8, decimals: u8) -> String {
    let d = digits.clamp(1, 7) as usize;
    let dec = (decimals as usize).min(d.saturating_sub(1));
    if dec > 0 {
        format!("{:0width$.prec$}", val.abs(), width = d + 1, prec = dec)
    } else {
        format!("{:0width$}", val.abs().round() as i64, width = d)
    }
}

/// Slice individual digit glyphs from an X-Plane `gen_LED` `-1.png` font strip
/// (`0 1 2 3 4 5 6 7 8 9 - . <space> <blank>`) and blit them centered at `(cx, cy)`.
#[allow(clippy::too_many_arguments)]
fn blit_led_glyphs(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    sheet: &SpriteImage,
    cx: f32,
    cy: f32,
    scale: f32,
    text: &str,
) {
    if sheet.w < 10 || sheet.h < 2 {
        return;
    }
    let cols: u32 = if sheet.w >= sheet.h.saturating_mul(11) {
        14
    } else if sheet.w >= sheet.h.saturating_mul(7) {
        10
    } else {
        return;
    };
    let gw = (sheet.w / cols).max(1);
    let gh = sheet.h;
    let draw_w = gw as f32 * scale;
    let draw_h = gh as f32 * scale;
    let total_w = draw_w * (text.len() as f32);
    let start_x = cx - total_w * 0.5;
    let start_y = cy - draw_h * 0.5;
    let inv_scale = 1.0 / scale.max(0.05);

    for (ci, ch) in text.chars().enumerate() {
        let glyph_idx: u32 = match ch {
            '0'..='9' => (ch as u32) - ('0' as u32),
            '-' if cols >= 11 => 10,
            '.' if cols >= 12 => 11,
            _ => continue,
        };
        if glyph_idx >= cols {
            continue;
        }
        let gx0 = start_x + ci as f32 * draw_w;
        let x0 = (gx0.floor() as i32).max(0);
        let x1 = ((gx0 + draw_w).ceil() as i32).min(dst_w as i32 - 1);
        let y0 = (start_y.floor() as i32).max(0);
        let y1 = ((start_y + draw_h).ceil() as i32).min(dst_h as i32 - 1);
        let src_x_base = glyph_idx * gw;

        for py in y0..=y1 {
            let sy = ((py as f32 - start_y) * inv_scale).floor() as i32;
            if sy < 0 || sy >= gh as i32 {
                continue;
            }
            for px in x0..=x1 {
                let lx = ((px as f32 - gx0) * inv_scale).floor() as i32;
                if lx < 0 || lx >= gw as i32 {
                    continue;
                }
                let sx = src_x_base + lx as u32;
                let si = ((sy as u32 * sheet.w + sx) * 4) as usize;
                let a = sheet.rgba[si + 3] as u32;
                if a < 16 {
                    continue;
                }
                let di = ((py as u32 * dst_w + px as u32) * 4) as usize;
                let inv_a = 255 - a;
                dst[di] = ((sheet.rgba[si] as u32 * a + dst[di] as u32 * inv_a) / 255) as u8;
                dst[di + 1] = ((sheet.rgba[si + 1] as u32 * a + dst[di + 1] as u32 * inv_a) / 255) as u8;
                dst[di + 2] = ((sheet.rgba[si + 2] as u32 * a + dst[di + 2] as u32 * inv_a) / 255) as u8;
                dst[di + 3] = 255;
            }
        }
    }
}

fn interp_keyframes(keys: &[(f32, f32)], val: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if val <= keys[0].0 {
        return keys[0].1;
    }
    let last = keys[keys.len() - 1];
    if val >= last.0 {
        return last.1;
    }
    for win in keys.windows(2) {
        let (x0, y0) = win[0];
        let (x1, y1) = win[1];
        if val >= x0 && val <= x1 {
            let span = (x1 - x0).abs();
            if span < 1e-6 {
                return y0;
            }
            let t = (val - x0) / (x1 - x0);
            return y0 + (y1 - y0) * t;
        }
    }
    last.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gen_led_glyph_slicer_and_keyframe_interp() {
        assert_eq!(format_led_value(68.5, 3, 1), "68.5");
        assert_eq!(format_led_value(164.0, 3, 0), "164");
        assert_eq!(format_led_value(430.0, 5, 0), "00430");

        let keys = vec![(0.0, -120.0), (50.0, 0.0), (100.0, 120.0)];
        assert!((interp_keyframes(&keys, 25.0) - (-60.0)).abs() < 1e-3);
        assert!((interp_keyframes(&keys, 75.0) - 60.0).abs() < 1e-3);

        // 14-column synthetic glyph sheet (28x2 pixels, 2x2 per glyph, bright at column 2)
        let mut sheet_rgba = vec![0u8; 28 * 2 * 4];
        for y in 0..2 {
            for x in 4..6 {
                let i = (y * 28 + x) * 4;
                sheet_rgba[i..i + 4].copy_from_slice(&[255, 200, 80, 255]);
            }
        }
        let sheet = SpriteImage {
            w: 28,
            h: 2,
            rgba: sheet_rgba,
        };
        let mut dst = vec![0u8; 16 * 4 * 4];
        blit_led_glyphs(&mut dst, 16, 4, &sheet, 8.0, 2.0, 1.0, "2");
        let lit_pixels = dst.chunks_exact(4).filter(|p| p[0] > 200).count();
        assert!(lit_pixels >= 1, "expected sliced glyph '2' to blit into target");
    }

    #[test]
    fn unnamed_show_condition_does_not_hide_b747_eicas() {
        let cond = PanelShowCondition {
            op: xpl_formats::PanelShowOp::Greater,
            value: 0.5,
            dataref: "[3]".to_string(),
        };
        assert!(show_condition_passes(&cond));
    }

    #[test]
    fn panel_lit_emissive_mask_and_radio_formatting() {
        assert_eq!(format_freq_10khz(11990.0, "118.00"), "119.90");
        assert_eq!(format_freq_10khz(11680.0, "110.50"), "116.80");
        assert_eq!(format_freq_10khz(0.0, "119.90"), "119.90");

        // Verify 1:1 instrument classification for Garmin 430, Clock/OAT, Compass, ADF, FMS
        assert!(classify_instrument("rad_GPS_430", "garmin_430") == AnimRole::Garmin430);
        assert!(classify_instrument("rad_GPS_430_screen", "garmin_430_screen") == AnimRole::Garmin430Screen);
        assert!(classify_instrument("ins_chrono_GA", "chrono_ga") == AnimRole::Clock);
        assert!(classify_instrument("ins_thermo_dig", "thermo_digital") == AnimRole::Thermo);
        assert!(classify_instrument("compass_GA", "compass_ga") == AnimRole::Compass);
        assert!(classify_instrument("rad_ADF1_GA", "rad_adf1_ga") == AnimRole::RadioAdf);
        assert!(classify_instrument("rad_FMS", "fms") == AnimRole::FmsCdu);

        // Dark metal pixel stays unlit, bright white dial tick gets warm amber glow
        let sample = SpriteImage {
            w: 2,
            h: 1,
            rgba: vec![30, 32, 35, 255, 240, 240, 240, 255],
        };
        let lit = tint_lit_sprite(&sample, LitStyle::WarmAnalog);
        assert_eq!(&lit.rgba[0..4], &[0, 0, 0, 0]);
        assert!(lit.rgba[4] > 200);
        assert!(lit.rgba[5] > 100 && lit.rgba[5] < lit.rgba[4]);
        assert!(lit.rgba[6] < lit.rgba[5]);
    }

    #[test]
    fn live_vector_efis_pfd_nd_fmc_render() {
        let mut buf = vec![0u8; 128 * 128 * 4];
        // Verify live vector primitives used on PFD (FD crossbars, ILS diamonds), ND (compass arc) & FMC CDU
        draw_arc(&mut buf, 128, 128, 64.0, 80.0, 42.0, -155.0, -25.0, [220, 235, 225, 255]);
        draw_line(&mut buf, 128, 128, 46.0, 64.0, 82.0, 64.0, [245, 70, 235, 255]);
        fill_rect(&mut buf, 128, 128, 61, 100, 6, 6, [245, 70, 235, 255]);
        draw_text_5x7(&mut buf, 128, 128, 10, 10, "IAS 142 ALT 2500", 1, [80, 255, 120, 255]);
        let magenta_px = buf.chunks_exact(4).filter(|p| p[0] > 200 && p[2] > 200 && p[1] < 100).count();
        let green_px = buf.chunks_exact(4).filter(|p| p[1] > 200 && p[0] < 120).count();
        assert!(magenta_px > 20, "expected magenta FD/ILS pixels (got {magenta_px})");
        assert!(green_px > 40, "expected green PFD/FMC text pixels (got {green_px})");
    }

    #[test]
    fn nd_renders_fms_route_and_tcas_blips() {
        let mut buf = vec![0u8; 256 * 256 * 4];
        let overlay = NdOverlay {
            route_pts_nm: vec![
                (0.0, 0.0, "KSEA".to_string()),
                (2.5, 8.0, "SEA".to_string()),
                (-3.0, 16.0, "OLM".to_string()),
            ],
            traffic_nm: vec![(3.0, 4.5, 5), (-6.0, 11.0, -12)],
            range_nm: 20.0,
        };
        draw_nd_route_and_tcas(&mut buf, 256, 256, 128.0, 220.0, 180.0, &overlay, Some((8, 8, 248, 248)));
        let magenta_px = buf.chunks_exact(4).filter(|p| p[0] > 210 && p[2] > 200 && p[1] < 100).count();
        let amber_px = buf.chunks_exact(4).filter(|p| p[0] > 210 && p[1] > 150 && p[2] < 80).count();
        assert!(magenta_px > 40, "ND must draw magenta FMS route legs (got {magenta_px})");
        assert!(amber_px > 10, "ND must draw amber TCAS proximate traffic blip (got {amber_px})");
    }

    #[test]
    fn zibo_live_pfd_and_eicas_render_from_datarefs() {
        let mut buf = vec![0u8; 2048 * 2048 * 4];
        draw_zibo_live_pfd_and_eicas(
            &mut buf, 2048, 2048, 12.5, -18.0, 165.0, 2450.0, 1800.0, 162.0, 14.0, 94.2, 93.8,
            685.0, 680.0,
        );
        let sky_px = buf.chunks_exact(4).filter(|p| p[2] > 170 && p[0] < 80).count();
        let brown_px = buf.chunks_exact(4).filter(|p| p[0] > 110 && p[1] > 60 && p[2] < 50).count();
        let magenta_px = buf.chunks_exact(4).filter(|p| p[0] > 210 && p[2] > 200 && p[1] < 100).count();
        assert!(sky_px > 5000, "PFD must render blue sky attitude pixels (got {sky_px})");
        assert!(brown_px > 5000, "PFD must render brown ground attitude pixels (got {brown_px})");
        assert!(magenta_px > 100, "PFD must render magenta Flight Director crossbars (got {magenta_px})");
    }

    #[test]
    fn zibo_live_mcp_and_radio_leds_render() {
        let mut buf = vec![0u8; 2048 * 2048 * 4];
        draw_zibo_live_mcp_and_radios(&mut buf, 2048, 2048, 250.0, 162.0, 10000.0, 11990.0, 11030.0, 2415.0);
        let amber_px = buf.chunks_exact(4).filter(|p| p[0] > 210 && p[1] > 140 && p[2] < 100).count();
        assert!(amber_px > 400, "MCP & Radio stack must draw warm amber 7-segment LEDs (got {amber_px})");
    }

    #[test]
    fn zibo_live_fmc_cdu_renders_active_legs() {
        let mut buf = vec![0u8; 2048 * 2048 * 4];
        let overlay = NdOverlay {
            route_pts_nm: vec![
                (0.0, 0.0, "KSEA".to_string()),
                (1.2, 5.5, "SEA".to_string()),
                (-2.8, 12.2, "OLM".to_string()),
            ],
            traffic_nm: Vec::new(),
            range_nm: 20.0,
        };
        draw_zibo_live_fmc_cdu(&mut buf, 2048, 2048, &overlay, 250.0, 10_000.0);
        let magenta_px = buf.chunks_exact(4).filter(|p| p[0] > 210 && p[2] > 200 && p[1] < 100).count();
        assert!(magenta_px > 80, "FMC CDU must render active magenta leg ident (got {magenta_px})");
    }

    #[test]
    fn garmin_430_renders_all_4_live_cockpit_pages() {
        let overlay = NdOverlay::default();
        let mut buffers = Vec::new();
        for page in 0..4u8 {
            let mut buf = vec![0u8; 256 * 128 * 4];
            render_garmin_430_screen(
                &mut buf, 256, 128, 8, 8, 240, 112,
                11990.0, 12170.0, 11030.0, 11680.0,
                210.0, 118.0, 0.4, true, page, 10.0, &overlay,
            );
            let non_zero = buf.chunks_exact(4).filter(|p| p[0] > 20 || p[1] > 20 || p[2] > 20).count();
            assert!(non_zero > 2000, "Garmin 430 page {page} must draw rich cockpit screen pixels");
            buffers.push(buf);
        }
        assert_ne!(buffers[0], buffers[1]);
        assert_ne!(buffers[1], buffers[2]);
        assert_ne!(buffers[2], buffers[3]);
    }

    #[test]
    fn gen_rotary_frame_slicer_selects_exact_frame() {
        // 3-frame horizontal sprite strip (each frame 4x4):
        // Frame 0 = pure Red, Frame 1 = pure Green, Frame 2 = pure Blue
        let mut rgba = vec![0u8; 12 * 4 * 4];
        for y in 0..4usize {
            for x in 0..12usize {
                let i = (y * 12 + x) * 4;
                if x < 4 {
                    rgba[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
                } else if x < 8 {
                    rgba[i..i + 4].copy_from_slice(&[0, 255, 0, 255]);
                } else {
                    rgba[i..i + 4].copy_from_slice(&[0, 0, 255, 255]);
                }
            }
        }
        let sheet = SpriteImage { w: 12, h: 4, rgba };
        let mut dst = vec![0u8; 16 * 16 * 4];
        blit_rotary_frame(&mut dst, 16, 16, &sheet, 8.0, 8.0, 1.0, 1, 3);
        let center_idx = (8 * 16 + 8) * 4;
        assert_eq!(dst[center_idx], 0);
        assert_eq!(dst[center_idx + 1], 255);
        assert_eq!(dst[center_idx + 2], 0);
        assert_eq!(classify_instrument("gen_rotary", "gen_rotary"), AnimRole::GenRotary);
        assert_eq!(classify_instrument("gen_rolling", "gen_rolling"), AnimRole::GenLed);
    }

    #[test]
    fn garmin_430_renders_live_fms_route_waypoints() {
        let mut overlay = NdOverlay::default();
        overlay.route_pts_nm = vec![
            (0.0, 0.0, "KSEA".to_string()),
            (1.5, 4.2, "PAE".to_string()),
            (-2.0, 9.8, "KPAE".to_string()),
        ];
        let mut buf_live = vec![0u8; 256 * 128 * 4];
        let mut buf_empty = vec![0u8; 256 * 128 * 4];
        render_garmin_430_screen(
            &mut buf_live, 256, 128, 8, 8, 240, 112,
            11990.0, 12170.0, 11030.0, 11680.0,
            210.0, 118.0, 0.0, true, 2, 10.0, &overlay,
        );
        render_garmin_430_screen(
            &mut buf_empty, 256, 128, 8, 8, 240, 112,
            11990.0, 12170.0, 11030.0, 11680.0,
            210.0, 118.0, 0.0, true, 2, 10.0, &NdOverlay::default(),
        );
        assert_ne!(buf_live, buf_empty, "Garmin FPL page must reflect live NdOverlay waypoints");
    }

    #[test]
    fn garmin_430_renders_direct_to_proc_vnav_msg_pages() {
        let overlay = NdOverlay::default();
        let mut pages = Vec::new();
        for page in 4..8u8 {
            let mut buf = vec![0u8; 256 * 128 * 4];
            render_garmin_430_screen_ext(
                &mut buf, 256, 128, 8, 8, 240, 112,
                11990.0, 12170.0, 11030.0, 11680.0,
                210.0, 118.0, 0.0, true, page, 10.0, &overlay,
                page == 4, page == 6, 1,
            );
            let lit = buf.chunks_exact(4).filter(|p| p[0] > 40 || p[1] > 40 || p[2] > 40).count();
            assert!(lit > 2000, "Garmin page {page} must draw rich cockpit screen pixels");
            pages.push(buf);
        }
        assert_ne!(pages[0], pages[1]);
        assert_ne!(pages[1], pages[2]);
        assert_ne!(pages[2], pages[3]);
    }

    #[test]
    fn digit_glyph_strip_filter_blocks_raw_font_sheets() {
        // Standard X-Plane 10 0123456789 font strips (e.g. 160x16, 200x20, 128x14)
        assert!(is_digit_glyph_strip(160, 16));
        assert!(is_digit_glyph_strip(200, 24));
        assert!(is_digit_glyph_strip(128, 14));
        // Normal square/rectangular dial sprites & needles must NOT be filtered
        assert!(!is_digit_glyph_strip(128, 128));
        assert!(!is_digit_glyph_strip(256, 128));
        assert!(!is_digit_glyph_strip(16, 96));
    }

    #[test]
    fn hsi_multiframe_layer2_and_layer4_font_guard_1to1() {
        assert!(should_skip_layer4_font_atlas("HSI_12GPS_BC"));
        assert!(should_skip_layer4_font_atlas("vvi_adap"));
        assert!(should_skip_layer4_font_atlas("ORBITER_horz"));
        assert!(should_skip_layer4_font_atlas("el_DH"));
        assert!(!should_skip_layer4_font_atlas("horizon_GA"));
        assert!(!should_skip_layer4_font_atlas("turn_slip_GA"));
    }

    #[test]
    fn space_shuttle_orbiter_meds_classification_1to1() {
        assert_eq!(classify_instrument("efis_orbiter", "ORBITER_horz"), AnimRole::EfisHorizon);
        assert_eq!(classify_instrument("efis_orbiter", "Orbiter_vert"), AnimRole::EfisHsi);
    }

    #[test]
    fn xp10_custom_round_limits_and_multicol_slicing_1to1() {
        // Verify exact Cessna 172SP Plane Maker P acf/_cus_rnd_* sweep angles (EGT, FF, OilT, OilP, Amps, Vac)
        let egt_lim = CustomGaugeLimit { lo_val: 0.0, hi_val: 1550.0, lo_ang_deg: 150.0, hi_ang_deg: 30.0 };
        assert!((egt_lim.angle_deg(775.0) - 90.0).abs() < 0.01);
        let ff_lim = CustomGaugeLimit { lo_val: 4.0, hi_val: 19.0, lo_ang_deg: 200.0, hi_ang_deg: 320.0 };
        assert!((ff_lim.angle_deg(11.5) - 260.0).abs() < 0.01);
        let vac_lim = CustomGaugeLimit { lo_val: 3.0, hi_val: 7.0, lo_ang_deg: 85.0, hi_ang_deg: -65.0 };
        assert!((vac_lim.angle_deg(5.0) - 10.0).abs() < 0.01);

        // Verify multi-column slicing (`ASI_preset_GA_200-2.png` 3-col, `turn-2.png` 2-col, `HSI-2.png` 6-col)
        let mut sheet = SpriteImage { w: 48, h: 4, rgba: vec![0u8; 48 * 4 * 4] };
        // Paint bright pixel in col 0 (x=8) and red pixel in col 1 (x=24)
        let i0 = (2 * 48 + 8) * 4;
        sheet.rgba[i0..i0 + 4].copy_from_slice(&[255, 255, 255, 255]);
        let i1 = (2 * 48 + 24) * 4;
        sheet.rgba[i1..i1 + 4].copy_from_slice(&[255, 0, 0, 255]);
        let col0 = sheet.slice_column(0, 3);
        assert_eq!((col0.w, col0.h), (16, 4));
        assert!(col0.has_visible_alpha());
        // Ensure col 1 red pixel did NOT leak into col 0
        assert!(!col0.rgba.chunks_exact(4).any(|p| p[0] > 200 && p[1] < 50));

        // Verify classification & slot mapping for TwinFuel, Suction, Amps, TurnCoord, ADF
        assert_eq!(classify_instrument("ins_fuel_round_twin_GA", "fuel_round_twin_ga"), AnimRole::TwinFuel);
        assert_eq!(classify_instrument("ins_adf_conven1_GA", "adf_conven1_ga"), AnimRole::Adf);
        assert_eq!(gauge_limit_slot("eng_rnd_EGT", "engine_egt", AnimRole::SmallEngineGauge), Some(12));
        assert_eq!(gauge_limit_slot("eng_rnd_FF", "engine_ff", AnimRole::SmallEngineGauge), Some(10));
        assert_eq!(gauge_limit_slot("ins_suction", "suction_ga", AnimRole::SmallEngineGauge), Some(26));
        assert_eq!(gauge_limit_slot("sqr_bat_amp", "sqr_batt_amps", AnimRole::SmallEngineGauge), Some(24));
    }

    #[test]
    fn xp10_extended_kind_bitmap_aliases_and_efis_map_1to1() {
        let mut catalog: HashMap<String, PathBuf> = HashMap::new();
        for stem in [
            "transponder_ga",
            "efis_disp_hdg",
            "efis_disp_alt",
            "map_s_bc",
            "horizon_glass_bc",
            "hsi_glass_bc",
            "asi_preset_bc",
            "asi_adap_ga",
            "vvi_6000_bc",
            "ott_ann_hdg",
            "ann_fuel_quantity",
        ] {
            catalog.insert(stem.to_string(), PathBuf::from(format!("/tmp/{stem}.png")));
        }
        let mk = |k: &str| AcfPanelInstrument {
            kind: k.to_string(),
            name: k.to_string(),
            image: String::new(),
            pos_x: 0.0,
            pos_y: 0.0,
            size: 1.0,
            dataref: String::new(),
            digits: 3,
            decimals: 0,
            keyframes: Vec::new(),
            show_conditions: Vec::new(),
        };
        assert_eq!(resolve_sprite_stem(&catalog, &mk("rad_transponder_GA")).as_deref(), Some("transponder_ga"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("EFIS_alt_disp")).as_deref(), Some("efis_disp_alt"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("EFIS_map_s_BC")).as_deref(), Some("map_s_bc"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("horiz_gls_BC")).as_deref(), Some("horizon_glass_bc"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("ins_HSI_gls_BC")).as_deref(), Some("hsi_glass_bc"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("asi_preset_BC_nodig")).as_deref(), Some("asi_preset_bc"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("asi_adap_GA_nodig")).as_deref(), Some("asi_adap_ga"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("vvi6k_BC")).as_deref(), Some("vvi_6000_bc"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("ott_hdg_ann")).as_deref(), Some("ott_ann_hdg"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("ann_fuel_quant")).as_deref(), Some("ann_fuel_quantity"));

        assert_eq!(classify_instrument("EFIS_map_s_BC", "map_s_bc"), AnimRole::EfisMap);
        assert_eq!(classify_instrument("horiz_gls_BC", "horizon_glass_bc"), AnimRole::EfisHorizon);
        assert_eq!(classify_instrument("EFIS_alt_disp", "efis_disp_alt"), AnimRole::AutopilotDisp);
        assert_eq!(classify_instrument("rad_transponder_GA", "transponder_ga"), AnimRole::RadioXpdr);
    }

    #[test]
    fn turboprop_eng_rnd_kind_resolver_1to1() {
        let mut catalog: HashMap<String, PathBuf> = HashMap::new();
        for stem in [
            "engine_itt",
            "engine_trq",
            "engine_n1",
            "engine_n2",
            "engine_cht",
            "fuel_round_tape",
            "chrono_bc",
            "ann_fuel_press",
            "ann_inverter",
        ] {
            catalog.insert(stem.to_string(), PathBuf::from(format!("/tmp/{stem}.png")));
        }
        let mk = |k: &str| AcfPanelInstrument {
            kind: k.to_string(),
            name: k.to_string(),
            image: String::new(),
            pos_x: 0.0,
            pos_y: 0.0,
            size: 1.0,
            dataref: String::new(),
            digits: 3,
            decimals: 0,
            keyframes: Vec::new(),
            show_conditions: Vec::new(),
        };
        assert_eq!(resolve_sprite_stem(&catalog, &mk("eng_rnd_ITT")).as_deref(), Some("engine_itt"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("eng_rnd_TRQ")).as_deref(), Some("engine_trq"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("eng_rnd_N1")).as_deref(), Some("engine_n1"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("ins_fuel_round_tape")).as_deref(), Some("fuel_round_tape"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("ins_chrono_BC")).as_deref(), Some("chrono_bc"));
        assert_eq!(resolve_sprite_stem(&catalog, &mk("ann_fuel_press_lo")).as_deref(), Some("ann_fuel_press"));
        assert_eq!(gauge_limit_slot("eng_rnd_ITT", "engine_itt", AnimRole::SmallEngineGauge), Some(11));
        assert_eq!(gauge_limit_slot("eng_rnd_TRQ", "engine_trq", AnimRole::SmallEngineGauge), Some(9));
    }

    #[test]
    fn transponder_3d_panel_renders_squawk_and_ident() {
        let mut buf_off = vec![0u8; 128 * 32 * 4];
        let mut buf_ident = vec![0u8; 128 * 32 * 4];
        render_transponder_3d(&mut buf_off, 128, 32, 8, 10, 1200, 3, false);
        render_transponder_3d(&mut buf_ident, 128, 32, 8, 10, 7700, 3, true);
        let green_ident = buf_ident.chunks_exact(4).filter(|p| p[1] > 220 && p[0] < 100).count();
        assert!(green_ident > 20, "Transponder IDENT flash must draw bright green pixels");
        assert_ne!(buf_off, buf_ident);
    }

    #[test]
    fn panel_txt_pivot_and_clock_thermo_separation() {
        let sample = "A\n750 version\n x   y  \n -12   4\t// offsets of needle center\n";
        assert_eq!(parse_instrument_txt_pivot(sample), (-12.0, 4.0));
        assert_ne!(
            classify_instrument("ins_chrono_GA", "chrono_ga"),
            classify_instrument("ins_thermo_dig", "thermo_digital")
        );
    }
}

/// Draw live `ACT RTE 1 LEGS` page directly onto Captain & FO 3D FMC CDU screens on Zibo's 2048x2048 panel.
fn draw_zibo_live_fmc_cdu(
    buf: &mut [u8],
    w: u32,
    h: u32,
    overlay: &NdOverlay,
    ias_kts: f32,
    alt_ft: f32,
) {
    let bg = [8u8, 10, 14, 255];
    let white = [235u8, 240, 245, 255];
    let magenta = [250u8, 70, 240, 255];
    let cyan = [85u8, 225, 250, 255];
    let green = [70u8, 245, 115, 255];

    for x0 in [14_i32, 568_i32] {
        fill_rect(buf, w, h, x0, 548, 396, 320, bg);
        draw_text_5x7(buf, w, h, x0 + 68, 560, "ACT RTE 1 LEGS   1/2", 2, white);
        if overlay.route_pts_nm.is_empty() {
            draw_text_5x7(buf, w, h, x0 + 24, 608, "KSEA RWY 16L", 2, magenta);
            draw_text_5x7(buf, w, h, x0 + 24, 650, "SEA  VOR 116.80", 2, white);
            draw_text_5x7(buf, w, h, x0 + 24, 692, "OLM  J1  FL180", 2, white);
        } else {
            for (idx, (r, f, ident)) in overlay.route_pts_nm.iter().take(4).enumerate() {
                let y = 602 + idx as i32 * 44;
                let dist = (r * r + f * f).sqrt();
                let col = if idx == 0 { magenta } else { white };
                let row = format!(
                    "{:<5} {:>4.1}NM  {:03}/{:05}",
                    ident,
                    dist.min(99.9),
                    ias_kts.clamp(120.0, 340.0).round() as i32,
                    alt_ft.clamp(1000.0, 41_000.0).round() as i32
                );
                draw_text_5x7(buf, w, h, x0 + 14, y, &row, 2, col);
            }
        }
        draw_text_5x7(buf, w, h, x0 + 14, 796, "<INDEX        PERF INIT>", 2, cyan);
        draw_text_5x7(buf, w, h, x0 + 14, 834, "FMC READY  VNAV/LNAV ARM", 2, green);
    }
}

/// Detect X-Plane 10 horizontal numeric font sheets (`0123456789.-+` strips, typically >= 5x wider than tall
/// and <= 48 px tall) so raw font sheets never bleed onto classic analog HSIs, variometers, or third-party dials.
pub fn is_digit_glyph_strip(w: u32, h: u32) -> bool {
    h > 0 && h <= 48 && w >= 60 && w >= h * 5
}

/// Return `true` when an X-Plane 10 instrument's `-4.png` layer is a multi-row numeric digit atlas
/// (`0123456789.-+` such as `HSI_12GPS_BC-4.png`, `vvi_adap-4.png`, `ORBITER_horz-4.png`) rather than a dial overlay.
pub fn should_skip_layer4_font_atlas(stem: &str) -> bool {
    let s = stem.to_ascii_lowercase();
    s.starts_with("rad_")
        || s.starts_with("engine_")
        || s.starts_with("multi_")
        || s.starts_with("clock_")
        || s.starts_with("chrono_")
        || s.starts_with("thermo_")
        || s.starts_with("ann_")
        || s.starts_with("garmin_")
        || s.starts_with("fms")
        || s.starts_with("hsi_")
        || s.starts_with("vvi_")
        || s.starts_with("alt_")
        || s.starts_with("asi_")
        || s.starts_with("el_")
        || s.starts_with("efis_")
        || s.starts_with("orbiter_")
}

/// Parse an X-Plane 10 instrument `.txt` specification (e.g. `ASI_adap_GA.txt`)
/// to extract the `(x, y)` center-of-rotation pixel offset from the instrument center.
pub fn parse_instrument_txt_pivot(text: &str) -> (f32, f32) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    // Skip header lines ("A", "750 version", "x y")
    while let Some(line) = lines.next() {
        let low = line.to_ascii_lowercase();
        if low.starts_with('x') && low.contains('y') {
            if let Some(vals) = lines.next() {
                let mut parts = vals.split_whitespace();
                let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                return (x, y);
            }
        }
    }
    (0.0, 0.0)
}

/// Render live 3D Cockpit Transponder (`XPDR`) 4-digit amber squawk code, mode (`STBY/ON/ALT`) & glowing `IDNT` flash.
#[allow(clippy::too_many_arguments)]
pub fn render_transponder_3d(
    buf: &mut [u8],
    w: u32,
    h: u32,
    tx: i32,
    ty: i32,
    squawk_code: u16,
    xpdr_mode: u8,
    ident_active: bool,
) {
    let mode_lbl = match xpdr_mode {
        0 => "OFF ",
        1 => "STBY",
        2 => "ON  ",
        _ => "ALT ",
    };
    let code_str = format!("{:04}", squawk_code.min(7777));
    draw_text_5x7(buf, w, h, tx, ty, mode_lbl, 1, [90, 220, 255, 255]);
    draw_text_5x7(buf, w, h, tx + 28, ty, &code_str, 1, [255, 155, 45, 255]);
    if ident_active {
        draw_text_5x7(buf, w, h, tx + 56, ty, "IDNT", 1, [65, 245, 95, 255]);
    }
}

/// Blit a single discrete frame `frame_idx` out of a horizontal `num_frames` X-Plane 10 `gen_rotary` / `gen_annunc` sprite strip.
#[allow(clippy::too_many_arguments)]
fn blit_rotary_frame(
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    sheet: &SpriteImage,
    cx: f32,
    cy: f32,
    scale: f32,
    frame_idx: usize,
    num_frames: usize,
) {
    let nf = num_frames.max(1);
    let fw = (sheet.w as usize / nf).max(1);
    let fh = sheet.h as usize;
    let fidx = frame_idx.min(nf - 1);
    let sx0 = fidx * fw;
    let out_w = (fw as f32 * scale).round().max(1.0) as i32;
    let out_h = (fh as f32 * scale).round().max(1.0) as i32;
    let dx0 = (cx - out_w as f32 * 0.5).round() as i32;
    let dy0 = (cy - out_h as f32 * 0.5).round() as i32;
    for oy in 0..out_h {
        let dy = dy0 + oy;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        let sy = ((oy as f32 / scale) as usize).min(fh - 1);
        for ox in 0..out_w {
            let dx = dx0 + ox;
            if dx < 0 || dx >= dst_w as i32 {
                continue;
            }
            let sx = sx0 + ((ox as f32 / scale) as usize).min(fw - 1);
            let si = (sy * sheet.w as usize + sx) * 4;
            let sa = sheet.rgba[si + 3] as f32 / 255.0;
            if sa < 0.02 {
                continue;
            }
            let di = (dy as usize * dst_w as usize + dx as usize) * 4;
            for c in 0..3 {
                dst[di + c] = (sheet.rgba[si + c] as f32 * sa + dst[di + c] as f32 * (1.0 - sa))
                    .clamp(0.0, 255.0) as u8;
            }
            dst[di + 3] = 255;
        }
    }
}

/// Render all 8 authentic X-Plane 10 Garmin GNS 430/530 pages directly into the 3D cockpit panel texture:
/// - Page 0: `NAV 1` Default NAV / Live CDI Bar
/// - Page 1: `NAV 2` Full-Color Moving Map with rotating aircraft, magenta GPS route & VORs
/// - Page 2: `FPL` Active Flight Plan (`NdOverlay` real FMS waypoints or KSEA default)
/// - Page 3: `NRST` Nearest Airports (`KSEA`, `KBFI`, `KRNT`, `KPAE`)
/// - Page 4: `DIRECT-TO` (`D->` interactive waypoint selection & `ACTIVATE? [ENT]`)
/// - Page 5: `PROC` Procedures (`ILS RWY 16L`, `RNAV 16R`, `VIS 34R`)
/// - Page 6: `VNAV` Vertical Navigation Profile
/// - Page 7: `MSG` System Messages (`RAIM AVAIL`, `ARRIVING WPT`)
#[allow(clippy::too_many_arguments)]
pub fn render_garmin_430_screen(
    buf: &mut [u8],
    w: u32,
    h: u32,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    com1_hz: f32,
    com1_stby_hz: f32,
    nav1_hz: f32,
    nav1_stby_hz: f32,
    hdg_deg: f32,
    ias_kts: f32,
    nav1_hdef: f32,
    cdi_is_gps: bool,
    page: u8,
    range_nm: f32,
    overlay: &NdOverlay,
) {
    render_garmin_430_screen_ext(
        buf, w, h, sx, sy, sw, sh, com1_hz, com1_stby_hz, nav1_hz, nav1_stby_hz, hdg_deg, ias_kts,
        nav1_hdef, cdi_is_gps, page, range_nm, overlay, false, false, 0,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn render_garmin_430_screen_ext(
    buf: &mut [u8],
    w: u32,
    h: u32,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    com1_hz: f32,
    com1_stby_hz: f32,
    nav1_hz: f32,
    nav1_stby_hz: f32,
    hdg_deg: f32,
    ias_kts: f32,
    nav1_hdef: f32,
    cdi_is_gps: bool,
    page: u8,
    range_nm: f32,
    overlay: &NdOverlay,
    tune_nav_selected: bool,
    obs_mode: bool,
    proc_idx: usize,
) {
    let split_x = sx + (sw * 34) / 100;
    let rw = (sx + sw - split_x).max(20);
    // Proportional font scale: 1x on small 2D bezels, 2x on mid screens, 3x on 430x240 3D UV screens!
    let ts: i32 = if sw >= 260 && sh >= 140 {
        3
    } else if sw >= 160 && sh >= 90 {
        2
    } else {
        1
    };
    let lh = 9 * ts;
    let c_act = format!("{}0", format_freq_10khz(com1_hz, "119.90"));
    let c_stb = format!("{}0", format_freq_10khz(com1_stby_hz, "121.70"));
    let n_act = format_freq_10khz(nav1_hz, "110.30");
    let n_stb = format_freq_10khz(nav1_stby_hz, "116.80");

    // Left blue COM/VLOC frequency column (1:1 Garmin GNS 430/530 look with COM/VLOC cyan tuning highlight!)
    fill_rect(buf, w, h, sx, sy, split_x - sx, sh, [12, 24, 158, 255]);
    fill_rect(buf, w, h, split_x, sy, rw, sh, [6, 11, 22, 255]);
    let box_y = if tune_nav_selected { sy + lh * 5 + 2 * ts } else { sy + lh * 2 + ts };
    fill_rect(buf, w, h, sx + ts, box_y, (split_x - sx - 2 * ts).max(2), 9 * ts, [42, 218, 238, 255]);
    draw_text_5x7(buf, w, h, sx + 3 * ts, sy + 2 * ts, "COM", ts, [225, 238, 255, 255]);
    draw_text_5x7(buf, w, h, sx + 3 * ts, sy + lh + ts, &c_act, ts, [255, 255, 255, 255]);
    draw_text_5x7(
        buf,
        w,
        h,
        sx + 3 * ts,
        sy + lh * 2 + 2 * ts,
        &c_stb,
        ts,
        if tune_nav_selected { [160, 210, 255, 255] } else { [10, 22, 48, 255] },
    );
    draw_text_5x7(buf, w, h, sx + 3 * ts, sy + lh * 3 + 4 * ts, "VLOC", ts, [225, 238, 255, 255]);
    draw_text_5x7(buf, w, h, sx + 3 * ts, sy + lh * 4 + 3 * ts, &n_act, ts, [255, 255, 255, 255]);
    draw_text_5x7(
        buf,
        w,
        h,
        sx + 3 * ts,
        sy + lh * 5 + 3 * ts,
        &n_stb,
        ts,
        if tune_nav_selected { [10, 22, 48, 255] } else { [160, 210, 255, 255] },
    );
    let src_col = if cdi_is_gps { [245, 70, 235, 255] } else { [55, 245, 95, 255] };
    let src_lbl = if obs_mode {
        "GPS OBS"
    } else if cdi_is_gps {
        "GPS ENR"
    } else {
        "VLOC"
    };
    draw_text_5x7(buf, w, h, sx + 3 * ts, sy + sh - 10 * ts, src_lbl, ts, src_col);

    let green = [55u8, 245, 95, 255];
    let magenta = [245u8, 70, 235, 255];
    let cyan = [80u8, 215, 255, 255];
    let yellow = [250u8, 215, 45, 255];
    let white = [235u8, 242, 248, 255];
    let max_chars = ((rw - 8 * ts).max(6 * ts) / (6 * ts)) as usize;
    let clip_txt = |s: &str| -> String { s.chars().take(max_chars).collect() };

    match page % 8 {
        0 => {
            // Page 0: NAV 1 — Default NAV with live CDI deviation bar
            let hdg_str = clip_txt(&format!("TRK{:03} GS{:03}", ((hdg_deg.rem_euclid(360.0)).round() as i32) % 360, ias_kts.max(0.0).round() as i32));
            draw_text_5x7(buf, w, h, split_x + 4 * ts, sy + 4 * ts, &clip_txt("KSEA->SEA"), ts, magenta);
            draw_line(buf, w, h, (split_x + 4 * ts) as f32, (sy + 14 * ts) as f32, (sx + sw - 4 * ts) as f32, (sy + 14 * ts) as f32, cyan);
            // Live CDI Scale & Needle
            let cdi_y = sy + 26 * ts;
            let cdi_cx = split_x + rw / 2;
            draw_line(buf, w, h, (split_x + 8 * ts) as f32, cdi_y as f32, (sx + sw - 8 * ts) as f32, cdi_y as f32, white);
            for d in -2..=2 {
                fill_rect(buf, w, h, cdi_cx + d * 10 * ts - ts, cdi_y - ts, 3 * ts, 3 * ts, white);
            }
            let needle_x = cdi_cx + (nav1_hdef.clamp(-2.0, 2.0) * 10.0 * ts as f32) as i32;
            fill_rect(buf, w, h, needle_x - ts, cdi_y - 6 * ts, 3 * ts, 13 * ts, src_col);
            draw_text_5x7(buf, w, h, split_x + 4 * ts, sy + 37 * ts, &hdg_str, ts, green);
            draw_text_5x7(buf, w, h, split_x + 4 * ts, sy + 49 * ts, &clip_txt("DIS 8.4NM"), ts, white);
            draw_text_5x7(buf, w, h, split_x + 4 * ts, sy + sh - 10 * ts, &clip_txt("NAV1 CDI"), ts, cyan);
        }
        1 => {
            // Page 1: NAV 2 — Full-Color Moving Map with rotating aircraft, magenta route & VORs!
            let cx = (split_x + rw / 2) as f32;
            let cy = (sy + sh / 2 + 4) as f32;
            let rad = (rw.min(sh) as f32 * 0.34).max(14.0);
            for i in 0..16 {
                let a0 = (i as f32 / 16.0) * std::f32::consts::TAU;
                let a1 = ((i + 1) as f32 / 16.0) * std::f32::consts::TAU;
                draw_line(
                    buf,
                    w,
                    h,
                    cx + a0.cos() * rad,
                    cy + a0.sin() * rad,
                    cx + a1.cos() * rad,
                    cy + a1.sin() * rad,
                    [36, 76, 128, 255],
                );
            }
            let h_rad = -hdg_deg.to_radians();
            let rot = |dx: f32, dy: f32| -> (f32, f32) {
                let scale = (rad / 24.0) * (10.0 / range_nm.max(2.0));
                let sxp = dx * scale;
                let syp = dy * scale;
                (
                    (cx + sxp * h_rad.cos() - syp * h_rad.sin()).clamp((split_x + 4) as f32, (sx + sw - 18) as f32),
                    (cy + sxp * h_rad.sin() + syp * h_rad.cos()).clamp((sy + 12) as f32, (sy + sh - 14) as f32),
                )
            };
            let p_ksea = rot(-10.0, 16.0);
            let p_sea = rot(0.0, -3.0);
            let p_pae = rot(12.0, -20.0);
            draw_line(buf, w, h, p_ksea.0, p_ksea.1, p_sea.0, p_sea.1, magenta);
            draw_line(buf, w, h, p_sea.0, p_sea.1, p_pae.0, p_pae.1, magenta);
            for (pt, lbl) in [(p_ksea, "SEA"), (p_pae, "PAE")] {
                fill_rect(buf, w, h, pt.0 as i32 - 2, pt.1 as i32 - 2, 4, 4, cyan);
                draw_text_5x7(buf, w, h, pt.0 as i32 + 3, pt.1 as i32 - 3, lbl, 1, white);
            }
            draw_line(buf, w, h, cx, cy - 5.0, cx - 4.0, cy + 4.0, yellow);
            draw_line(buf, w, h, cx, cy - 5.0, cx + 4.0, cy + 4.0, yellow);
            draw_line(buf, w, h, cx - 4.0, cy + 4.0, cx + 4.0, cy + 4.0, yellow);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt(&format!("MAP {:2.0}NM", range_nm)), 1, cyan);
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("NAV2 MAP"), 1, green);
        }
        2 => {
            // Page 2: FPL — Live Active Flight Plan from `NdOverlay` (works at any airport / any aircraft!)
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt("ACTIVE FPL"), 1, cyan);
            draw_line(buf, w, h, (split_x + 4) as f32, (sy + 12) as f32, (sx + sw - 4) as f32, (sy + 12) as f32, cyan);
            if !overlay.route_pts_nm.is_empty() {
                for (i, (rx, fy, ident)) in overlay.route_pts_nm.iter().take(4).enumerate() {
                    let dist = (rx * rx + fy * fy).sqrt();
                    let prefix = if i == 0 { ">" } else { " " };
                    let col = if i == 0 { magenta } else { white };
                    let row = if rw < 78 {
                        format!("{prefix}{:<4}{:2.0}N", ident, dist.min(99.0))
                    } else {
                        format!("{prefix}{:<4} {:4.1}NM", ident, dist.min(99.9))
                    };
                    draw_text_5x7(buf, w, h, split_x + 4, sy + 16 + i as i32 * 11, &clip_txt(&row), 1, col);
                }
            } else {
                draw_text_5x7(buf, w, h, split_x + 4, sy + 16, &clip_txt("->SEA  8.4NM"), 1, magenta);
                draw_text_5x7(buf, w, h, split_x + 4, sy + 27, &clip_txt("  PAE 26.1NM"), 1, white);
                draw_text_5x7(buf, w, h, split_x + 4, sy + 38, &clip_txt("  BLI 48.5NM"), 1, white);
                draw_text_5x7(buf, w, h, split_x + 4, sy + 49, &clip_txt("  YVR 18.2NM"), 1, green);
            }
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("FPL 3/4"), 1, cyan);
        }
        3 => {
            // Page 3: NRST — Nearest Airports
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt("NEAREST APT"), 1, cyan);
            draw_line(buf, w, h, (split_x + 4) as f32, (sy + 12) as f32, (sx + sw - 4) as f32, (sy + 12) as f32, cyan);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 16, &clip_txt("KSEA  1.8NM"), 1, green);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 27, &clip_txt("KBFI  4.9NM"), 1, white);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 38, &clip_txt("KRNT  5.4NM"), 1, white);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 49, &clip_txt("KPAE 24.2NM"), 1, white);
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("NRST 4/4"), 1, cyan);
        }
        4 => {
            // Page 4: DIRECT-TO (D->) interactive waypoint popup
            let target = overlay
                .route_pts_nm
                .last()
                .map(|(_, _, id)| id.as_str())
                .unwrap_or("KPAE");
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt("DIRECT TO"), 1, magenta);
            draw_line(buf, w, h, (split_x + 4) as f32, (sy + 12) as f32, (sx + sw - 4) as f32, (sy + 12) as f32, magenta);
            fill_rect(buf, w, h, split_x + 4, sy + 15, (rw - 10).max(24), 11, [42, 218, 238, 255]);
            draw_text_5x7(buf, w, h, split_x + 6, sy + 17, &clip_txt(&format!("WPT  {target}")), 1, [10, 22, 48, 255]);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 30, &clip_txt("DTK 342  14NM"), 1, white);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 42, &clip_txt("ACTIVATE? ENT"), 1, yellow);
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("D->  ENT/CLR"), 1, magenta);
        }
        5 => {
            // Page 5: PROC — Instrument Approach Procedures
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt("PROCEDURES"), 1, cyan);
            draw_line(buf, w, h, (split_x + 4) as f32, (sy + 12) as f32, (sx + sw - 4) as f32, (sy + 12) as f32, cyan);
            let procs = ["ILS RWY 16L", "RNAV RWY 16R", "VIS RWY 34R"];
            for (i, lbl) in procs.iter().enumerate() {
                let y = sy + 16 + i as i32 * 12;
                if i == proc_idx % 3 {
                    fill_rect(buf, w, h, split_x + 3, y - 1, (rw - 8).max(20), 10, [42, 218, 238, 255]);
                    draw_text_5x7(buf, w, h, split_x + 5, y + 1, &clip_txt(lbl), 1, [10, 22, 48, 255]);
                } else {
                    draw_text_5x7(buf, w, h, split_x + 5, y + 1, &clip_txt(lbl), 1, white);
                }
            }
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("PROC LOAD ENT"), 1, green);
        }
        6 => {
            // Page 6: VNAV — Vertical Navigation Profile
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt("VNAV PROFILE"), 1, cyan);
            draw_line(buf, w, h, (split_x + 4) as f32, (sy + 12) as f32, (sx + sw - 4) as f32, (sy + 12) as f32, cyan);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 16, &clip_txt("TGT  2500FT"), 1, white);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 28, &clip_txt("VSR -500FPM"), 1, green);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 40, &clip_txt("BY  SEA 4NM"), 1, magenta);
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("VNAV ACTIVE"), 1, cyan);
        }
        _ => {
            // Page 7: MSG — System Messages
            draw_text_5x7(buf, w, h, split_x + 4, sy + 3, &clip_txt("MESSAGES"), 1, yellow);
            draw_line(buf, w, h, (split_x + 4) as f32, (sy + 12) as f32, (sx + sw - 4) as f32, (sy + 12) as f32, yellow);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 16, &clip_txt("RAIM AVAIL"), 1, green);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 28, &clip_txt("APR ARMED"), 1, white);
            draw_text_5x7(buf, w, h, split_x + 4, sy + 40, &clip_txt("GPS 3D NAV"), 1, cyan);
            draw_text_5x7(buf, w, h, split_x + 4, sy + sh - 10, &clip_txt("MSG  CLR EXIT"), 1, yellow);
        }
    }
}

/// Draw live MCP Course/IAS/HDG/ALT LEDs and COM1/NAV1/XPDR radio LEDs onto Zibo 737-800X's 2048x2048 panel.
#[allow(clippy::too_many_arguments)]
fn draw_zibo_live_mcp_and_radios(
    buf: &mut [u8],
    w: u32,
    h: u32,
    mcp_ias: f32,
    mcp_hdg: f32,
    mcp_alt: f32,
    com1_hz: f32,
    nav1_hz: f32,
    xpdr: f32,
) {
    let led_bg = [18u8, 16, 20, 255];
    let mcp_col = [235u8, 240, 248, 255];
    let radio_amber = [255u8, 175, 55, 255];

    // MCP window block on Panel_Preview.png (top-right of lower-half: x=1715..2040, y=1022..1195)
    fill_rect(buf, w, h, 1715, 1022, 325, 172, led_bg);
    let ias_s = format!("{:03}", mcp_ias.clamp(100.0, 399.0).round() as i32);
    let hdg_s = format!("{:03}", ((mcp_hdg.rem_euclid(360.0)).round() as i32) % 360);
    let alt_s = format!("{:05}", mcp_alt.clamp(0.0, 50_000.0).round() as i32);
    draw_text_5x7(buf, w, h, 1724, 1034, &ias_s, 4, mcp_col);
    draw_text_5x7(buf, w, h, 1724, 1094, &hdg_s, 4, mcp_col);
    draw_text_5x7(buf, w, h, 1860, 1094, &alt_s, 4, mcp_col);

    // Pedestal COM1 / NAV1 / XPDR warm amber LEDs (x=1720..2040, y=1268..1470)
    let com1_s = format!("{:6.2}", com1_hz / 100.0);
    let nav1_s = format!("{:6.2}", nav1_hz / 100.0);
    let xpdr_s = format!("{:04}", xpdr.clamp(0.0, 7777.0).round() as i32);
    fill_rect(buf, w, h, 1724, 1272, 165, 36, led_bg);
    draw_text_5x7(buf, w, h, 1732, 1280, &com1_s, 3, radio_amber);
    fill_rect(buf, w, h, 1724, 1324, 165, 36, led_bg);
    draw_text_5x7(buf, w, h, 1732, 1332, &nav1_s, 3, radio_amber);
    fill_rect(buf, w, h, 1460, 1218, 120, 38, led_bg);
    draw_text_5x7(buf, w, h, 1472, 1226, &xpdr_s, 3, radio_amber);
}

/// Draw live Boeing 737-800X Captain & FO Primary Flight Displays (rotating sky/ground horizon,
/// pitch ladder, Flight Director crossbars, live IAS/ALT/HDG readouts) and Upper EICAS (N1% & EGT)
/// directly onto the 2048x2048 study-level glass panel texture.
#[allow(clippy::too_many_arguments)]
fn draw_zibo_live_pfd_and_eicas(
    buf: &mut [u8],
    w: u32,
    h: u32,
    pitch_deg: f32,
    roll_deg: f32,
    ias_kts: f32,
    alt_ft: f32,
    vsi_fpm: f32,
    hdg_deg: f32,
    fd_pitch_deg: f32,
    n1_l: f32,
    n1_r: f32,
    egt_l: f32,
    egt_r: f32,
) {
    let sky = [28u8, 128, 212, 255];
    let ground = [138u8, 86, 40, 255];
    let white = [245u8, 248, 252, 255];
    let green = [65u8, 248, 115, 255];
    let magenta = [250u8, 65, 238, 255];
    let black = [10u8, 12, 16, 255];

    let roll_rad = roll_deg.to_radians();
    let (sr, cr) = roll_rad.sin_cos();
    let pitch_px = pitch_deg.clamp(-30.0, 30.0) * 4.2;

    // Captain PFD (bottom row) & FO PFD (middle row): AI center at x=230, y=1770 / 1260
    for cy in [1770_i32, 1260_i32] {
        let cx = 230_i32;
        let hw = 108_i32;
        let hh = 112_i32;
        // 1. Live rotating & pitching sky/ground artificial horizon
        for dy in -hh..=hh {
            let py = cy + dy;
            if py < 0 || py >= h as i32 {
                continue;
            }
            for dx in -hw..=hw {
                let px = cx + dx;
                if px < 0 || px >= w as i32 {
                    continue;
                }
                // Rotate screen offset by -roll to get horizon-relative vertical coordinate
                let ry = -(dx as f32) * sr + (dy as f32) * cr - pitch_px;
                let col = if ry.abs() < 1.6 {
                    white
                } else if ry < 0.0 {
                    sky
                } else {
                    ground
                };
                let idx = ((py as u32 * w + px as u32) * 4) as usize;
                buf[idx..idx + 4].copy_from_slice(&col);
            }
        }
        // Pitch ladder ticks (+10°, -10°)
        for p_mark in [-10.0_f32, 10.0_f32] {
            let off_y = -(p_mark - pitch_deg) * 4.2;
            if off_y.abs() < (hh as f32 - 14.0) {
                let x0 = cx as f32 - 26.0 * cr - off_y * sr;
                let y0 = cy as f32 - 26.0 * sr + off_y * cr;
                let x1 = cx as f32 + 26.0 * cr - off_y * sr;
                let y1 = cy as f32 + 26.0 * sr + off_y * cr;
                draw_line(buf, w, h, x0, y0, x1, y1, white);
            }
        }
        // Fixed aircraft boresight wings + magenta Flight Director crossbars
        fill_rect(buf, w, h, cx - 5, cy - 5, 10, 10, [255, 220, 40, 255]);
        fill_rect(buf, w, h, cx - 44, cy - 3, 28, 6, black);
        fill_rect(buf, w, h, cx + 16, cy - 3, 28, 6, black);
        draw_line(buf, w, h, (cx - 44) as f32, cy as f32, (cx - 16) as f32, cy as f32, white);
        draw_line(buf, w, h, (cx + 16) as f32, cy as f32, (cx + 44) as f32, cy as f32, white);
        let fd_dy = ((pitch_deg - fd_pitch_deg) * 3.5).clamp(-65.0, 65.0);
        draw_line(buf, w, h, (cx - 52) as f32, cy as f32 + fd_dy, (cx + 52) as f32, cy as f32 + fd_dy, magenta);
        draw_line(buf, w, h, cx as f32, (cy - 52) as f32, cx as f32, (cy + 52) as f32, magenta);

        // 2. Live IAS Speed Box (left tape)
        fill_rect(buf, w, h, 22, cy - 22, 86, 44, black);
        let ias_str = format!("{:03}", ias_kts.clamp(0.0, 999.0).round() as i32);
        draw_text_5x7(buf, w, h, 34, cy - 10, &ias_str, 3, white);

        // 3. Live Altitude Box (right tape)
        fill_rect(buf, w, h, 368, cy - 22, 118, 44, black);
        let alt_str = format!("{:05}", alt_ft.clamp(0.0, 60_000.0).round() as i32);
        draw_text_5x7(buf, w, h, 374, cy - 10, &alt_str, 3, white);

        // 4. Live VSI digital readout + Heading readout
        let vsi_str = format!("{:+05}", vsi_fpm.clamp(-9999.0, 9999.0).round() as i32);
        fill_rect(buf, w, h, 376, cy - 154, 108, 22, black);
        draw_text_5x7(buf, w, h, 382, cy - 150, &vsi_str, 2, green);
        let hdg_str = format!("{:03}", ((hdg_deg.rem_euclid(360.0)).round() as i32) % 360);
        fill_rect(buf, w, h, cx - 28, cy + 178, 56, 22, black);
        draw_text_5x7(buf, w, h, cx - 20, cy + 182, &hdg_str, 2, white);
    }

    // 5. Upper EICAS (bottom-center display: ENG1/ENG2 N1% & EGT live boxes + arcs)
    let n1_vals = [(1116_i32, 1620_i32, n1_l), (1266_i32, 1620_i32, n1_r)];
    for (gx, gy, n1) in n1_vals {
        fill_rect(buf, w, h, gx - 2, gy - 42, 74, 24, black);
        let n1_s = format!("{:4.1}", n1.clamp(0.0, 115.0));
        draw_text_5x7(buf, w, h, gx + 4, gy - 37, &n1_s, 2, white);
        // Live N1 arc sweep
        let sweep = (n1.clamp(0.0, 105.0) / 105.0) * 210.0;
        draw_arc(buf, w, h, gx as f32 + 12.0, gy as f32 + 16.0, 38.0, -210.0, -210.0 + sweep, green);
    }
    let egt_vals = [(1116_i32, 1732_i32, egt_l), (1266_i32, 1732_i32, egt_r)];
    for (gx, gy, egt) in egt_vals {
        fill_rect(buf, w, h, gx - 2, gy - 14, 70, 24, black);
        let egt_s = format!("{:3.0}", egt.clamp(0.0, 999.0));
        draw_text_5x7(buf, w, h, gx + 10, gy - 9, &egt_s, 2, white);
    }
}

/// Draw live FMS/Airway/SimBrief magenta route legs, waypoint diamonds + labels, and
/// TCAS/VATSIM traffic blips onto a 3D glass cockpit Navigation Display buffer.
#[allow(clippy::too_many_arguments)]
fn draw_nd_route_and_tcas(
    buf: &mut [u8],
    w: u32,
    h: u32,
    ac_x: f32,
    ac_y: f32,
    radius_px: f32,
    overlay: &NdOverlay,
    clip: Option<(i32, i32, i32, i32)>,
) {
    let range_nm = overlay.range_nm.max(5.0);
    let px_per_nm = radius_px / range_nm;
    let in_clip = |x: f32, y: f32| -> bool {
        if let Some((x0, y0, x1, y1)) = clip {
            let xi = x as i32;
            let yi = y as i32;
            xi >= x0 && xi <= x1 && yi >= y0 && yi <= y1
        } else {
            true
        }
    };

    let magenta = [250, 68, 240, 255];
    let white = [240, 245, 250, 255];
    let amber = [255, 190, 40, 255];
    let cyan = [85, 235, 255, 255];

    // 1. Active FMS / Airway route legs (double-pixel bold magenta)
    for pair in overlay.route_pts_nm.windows(2) {
        let (r0, f0, _) = &pair[0];
        let (r1, f1, _) = &pair[1];
        let x0 = ac_x + r0 * px_per_nm;
        let y0 = ac_y - f0 * px_per_nm;
        let x1 = ac_x + r1 * px_per_nm;
        let y1 = ac_y - f1 * px_per_nm;
        if in_clip(x0, y0) || in_clip(x1, y1) {
            draw_line(buf, w, h, x0, y0, x1, y1, magenta);
            draw_line(buf, w, h, x0 + 1.0, y0, x1 + 1.0, y1, magenta);
        }
    }

    // 2. Waypoint diamonds + ident labels
    for (idx, (r, f, ident)) in overlay.route_pts_nm.iter().enumerate() {
        let x = ac_x + r * px_per_nm;
        let y = ac_y - f * px_per_nm;
        if !in_clip(x, y) {
            continue;
        }
        let col = if idx <= 1 { magenta } else { white };
        let s = if radius_px > 200.0 { 6.0 } else { 4.0 };
        draw_line(buf, w, h, x, y - s, x + s, y, col);
        draw_line(buf, w, h, x + s, y, x, y + s, col);
        draw_line(buf, w, h, x, y + s, x - s, y, col);
        draw_line(buf, w, h, x - s, y, x, y - s, col);
        let text_scale = if radius_px > 200.0 { 2 } else { 1 };
        draw_text_5x7(buf, w, h, (x + s + 4.0) as i32, (y - 4.0) as i32, ident, text_scale, col);
    }

    // 3. TCAS / VATSIM traffic diamonds with relative altitude tag
    for (r, f, rel_fl) in &overlay.traffic_nm {
        let x = ac_x + r * px_per_nm;
        let y = ac_y - f * px_per_nm;
        if !in_clip(x, y) {
            continue;
        }
        let dist_nm = (r * r + f * f).sqrt();
        let is_ta = dist_nm < 6.5 && rel_fl.abs() <= 12;
        let col = if is_ta { amber } else { cyan };
        let s = if radius_px > 200.0 { 7.0 } else { 4.0 };
        if is_ta {
            fill_rect(buf, w, h, (x - s * 0.7) as i32, (y - s * 0.7) as i32, (s * 1.4) as i32, (s * 1.4) as i32, col);
        } else {
            draw_line(buf, w, h, x, y - s, x + s, y, col);
            draw_line(buf, w, h, x + s, y, x, y + s, col);
            draw_line(buf, w, h, x, y + s, x - s, y, col);
            draw_line(buf, w, h, x - s, y, x, y - s, col);
        }
        let tag = if *rel_fl >= 0 {
            format!("+{:02}", (*rel_fl).min(99))
        } else {
            format!("-{:02}", (-*rel_fl).min(99))
        };
        let text_scale = if radius_px > 200.0 { 2 } else { 1 };
        draw_text_5x7(buf, w, h, (x - 10.0) as i32, (y + s + 3.0) as i32, &tag, text_scale, col);
    }
}
