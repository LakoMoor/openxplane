use std::path::Path;
use std::sync::Arc;
use xpl_dataref::DataRefStore;

/// Live dynamic 3D cockpit instrument panel texture.
///
/// Loads the aircraft's base `Panel.png` (e.g. `cockpit_3d/-PANELS-/Panel.png`),
/// composites real-time analog instruments (Six-Pack + RPM + Radio/AP + switch LEDs)
/// into the instrument bay, and uploads the RGBA buffer to the GPU texture bound to
/// `ATTR_cockpit` geometry.
pub struct DynamicCockpitPanel {
    width: u32,
    height: u32,
    is_glass: bool,
    base_rgba: Vec<u8>,
    frame_rgba: Vec<u8>,
    texture: wgpu::Texture,
    pub bind_group: Arc<wgpu::BindGroup>,
}

impl DynamicCockpitPanel {
    pub fn load(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        aircraft_dir: &Path,
        is_glass: bool,
    ) -> Option<Self> {
        let panel_path = [
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel.png"),
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel_General.png"),
            aircraft_dir.join("cockpit/-PANELS-/Panel_General.png"),
            aircraft_dir.join("cockpit/-PANELS-/Panel.png"),
            aircraft_dir.join("cockpit_3d/-PANELS-/Panel_Preview.png"),
        ]
        .into_iter()
        .find(|p| p.is_file())?;

        let img = image::open(&panel_path).ok()?.to_rgba8();
        let (width, height) = img.dimensions();
        let base_rgba = img.into_raw();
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
            "Loaded dynamic 3D cockpit panel {:?} ({}x{})",
            panel_path.file_name().unwrap_or_default(),
            width,
            height
        );

        Some(Self {
            width,
            height,
            is_glass,
            base_rgba,
            frame_rgba,
            texture,
            bind_group,
        })
    }

    /// Redraw live instruments (analog Six-Pack + GNS 430 or Airliner PFD/ND/EICAS) and upload.
    pub fn update(&mut self, queue: &wgpu::Queue, dr: &DataRefStore) {
        self.frame_rgba.copy_from_slice(&self.base_rgba);

        let w = self.width as i32;
        let h = self.height as i32;

        let ias = dr.get("sim/flightmodel/position/indicated_airspeed");
        let pitch = dr.get("sim/flightmodel/position/theta");
        let roll = dr.get("sim/flightmodel/position/phi");
        let hdg = dr.get("sim/flightmodel/position/psi");
        let rpm = dr.get("sim/flightmodel/engine/POINT_tacrad[0]") * 60.0 / std::f32::consts::TAU;
        let n1 = dr.get("sim/cockpit2/engine/indicators/N1_percent[0]").max(22.0);
        let flaps_g = dr.get("sim/cockpit2/controls/flap_ratio");

        if self.is_glass {
            let mfd_w = (w as f32 * 0.28) as i32;
            let mfd_h = (h as f32 * 0.34) as i32;
            let top_y = (h as f32 * 0.14) as i32;

            // 1. PFD (Primary Flight Display: Artificial Horizon + Cyan IAS / Green ALT Tapes)
            let pfd_x = (w as f32 * 0.06) as i32;
            self.fill_rect(pfd_x, top_y, mfd_w, mfd_h, [10, 14, 22, 255]);
            self.draw_attitude_gauge(
                pfd_x + mfd_w / 2,
                top_y + mfd_h / 2,
                (mfd_w.min(mfd_h) as f32 * 0.34) as i32,
                pitch,
                roll,
            );
            self.fill_rect(pfd_x + 8, top_y + 18, 28, mfd_h - 36, [24, 34, 48, 255]);
            let ias_bar = ((ias / 340.0).clamp(0.0, 1.0) * (mfd_h - 44) as f32) as i32;
            self.fill_rect(pfd_x + 12, top_y + mfd_h - 22 - ias_bar, 20, ias_bar, [56, 189, 248, 255]);
            self.fill_rect(pfd_x + mfd_w - 36, top_y + 18, 28, mfd_h - 36, [24, 34, 48, 255]);
            self.fill_rect(pfd_x + mfd_w - 32, top_y + mfd_h / 2 - 10, 20, 20, [74, 222, 128, 255]);

            // 2. ND (Navigation Display: Compass Rose + Magenta FMS Course)
            let nd_x = (w as f32 * 0.37) as i32;
            self.fill_rect(nd_x, top_y, mfd_w, mfd_h, [6, 10, 16, 255]);
            self.draw_gauge_dial(
                nd_x + mfd_w / 2,
                top_y + mfd_h / 2,
                (mfd_w.min(mfd_h) as f32 * 0.40) as i32,
                hdg / 360.0,
                [232, 80, 245, 255],
            );

            // 3. EICAS (4-Engine N1% Bars + Flaps Bar)
            let ei_x = (w as f32 * 0.68) as i32;
            self.fill_rect(ei_x, top_y, mfd_w, mfd_h, [10, 14, 20, 255]);
            let bar_w = (mfd_w - 40) / 4;
            for eng in 0..4 {
                let bx = ei_x + 12 + eng * (bar_w + 6);
                let bh_max = mfd_h - 60;
                self.fill_rect(bx, top_y + 24, bar_w, bh_max, [24, 32, 42, 255]);
                let fill_h = ((n1 / 105.0).clamp(0.0, 1.0) * bh_max as f32) as i32;
                let col = if n1 > 96.0 { [250, 204, 21, 255] } else { [74, 222, 128, 255] };
                self.fill_rect(bx + 2, top_y + 24 + bh_max - fill_h, bar_w - 4, fill_h, col);
            }
            self.fill_rect(ei_x + 12, top_y + mfd_h - 24, mfd_w - 24, 12, [30, 38, 48, 255]);
            let fl_w = ((mfd_w - 24) as f32 * flaps_g.clamp(0.0, 1.0)) as i32;
            self.fill_rect(ei_x + 12, top_y + mfd_h - 24, fl_w, 12, [56, 189, 248, 255]);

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
            return;
        }
        let throttle = dr.get("sim/cockpit2/engine/actuators/throttle_ratio[0]");
        let flaps = dr.get("sim/cockpit2/controls/flap_ratio");

        // Six-Pack gauge centers mapped onto Cessna 172SP Panel.png bay (x: 20%..52%, y: 46%..66%)
        let r = (h as f32 * 0.068) as i32;
        let col1 = (w as f32 * 0.215) as i32;
        let col2 = (w as f32 * 0.305) as i32;
        let col3 = (w as f32 * 0.395) as i32;
        let col4 = (w as f32 * 0.485) as i32;
        let row1 = (h as f32 * 0.485) as i32;
        let row2 = (h as f32 * 0.635) as i32;

        // 1. Airspeed Indicator (KIAS 0..160)
        self.draw_gauge_dial(col1, row1, r, (ias / 160.0).clamp(0.0, 1.0), [245, 245, 245, 255]);
        // 2. Attitude Indicator (Artificial Horizon)
        self.draw_attitude_gauge(col2, row1, r, pitch, roll);
        // 3. Altimeter (simulated hand)
        self.draw_gauge_dial(col3, row1, r, (ias * 0.01 + 0.13) % 1.0, [250, 220, 90, 255]);
        // 4. Turn Coordinator / Roll
        self.draw_gauge_dial(col1, row2, r, ((roll + 45.0) / 90.0).clamp(0.0, 1.0), [220, 240, 255, 255]);
        // 5. Heading Indicator
        self.draw_gauge_dial(col2, row2, r, (hdg / 360.0).rem_euclid(1.0), [255, 165, 50, 255]);
        // 6. Vertical Speed Indicator
        self.draw_gauge_dial(col3, row2, r, ((pitch + 20.0) / 40.0).clamp(0.0, 1.0), [240, 240, 240, 255]);
        // 7. Tachometer (RPM) & Flaps
        self.draw_gauge_dial(col4, row1, (r as f32 * 0.85) as i32, (rpm / 3000.0).clamp(0.0, 1.0), [80, 235, 140, 255]);
        self.draw_gauge_dial(col4, row2, (r as f32 * 0.85) as i32, flaps.clamp(0.0, 1.0), [90, 200, 255, 255]);

        // Radio stack & switch annunciator LEDs in the center black avionics stack (x: 56%..66%)
        let stack_x = (w as f32 * 0.568) as i32;
        let stack_w = (w as f32 * 0.092) as i32;
        let led_defs = [
            ("sim/cockpit2/engine/actuators/fuel_pump_on[0]", [52, 211, 153, 255]),
            ("sim/cockpit2/switches/beacon_on", [248, 113, 113, 255]),
            ("sim/cockpit2/switches/landing_lights_on", [250, 204, 21, 255]),
            ("sim/cockpit2/switches/navigation_lights_on", [56, 189, 248, 255]),
            ("sim/cockpit2/switches/strobe_lights_on", [240, 248, 255, 255]),
            ("sim/cockpit2/ice/ice_pitot_heat_on_pilot", [251, 146, 60, 255]),
        ];
        for (i, (key, on_col)) in led_defs.iter().enumerate() {
            let on = dr.get(key) >= 0.5;
            let col = if on { *on_col } else { [35, 42, 50, 255] };
            let y0 = (h as f32 * (0.43 + i as f32 * 0.036)) as i32;
            self.fill_rect(stack_x + 8, y0, stack_w - 16, 18, col);
        }

        // Throttle power bar below annunciators
        let bar_y = (h as f32 * 0.67) as i32;
        self.fill_rect(stack_x + 8, bar_y, stack_w - 16, 14, [28, 34, 42, 255]);
        let fill_w = ((stack_w - 16) as f32 * throttle.clamp(0.0, 1.0)) as i32;
        self.fill_rect(stack_x + 8, bar_y, fill_w, 14, [56, 189, 248, 255]);

        // Garmin GNS 430 GPS Moving-Map Display + Red LED COM/NAV Radio Stack
        let gns_x = stack_x + 8;
        let gns_y = (h as f32 * 0.72) as i32;
        let gns_w = (stack_w - 16).max(60);
        let gns_h = (h as f32 * 0.16) as i32;
        // Dark outer bezel
        self.fill_rect(gns_x, gns_y, gns_w, gns_h, [12, 16, 22, 255]);
        // Left frequency sidebar (classic Garmin blue box)
        let side_w = gns_w / 3;
        self.fill_rect(gns_x + 4, gns_y + 4, side_w - 4, gns_h - 8, [18, 52, 168, 255]);
        // Active COM/NAV bars inside blue sidebar
        self.fill_rect(gns_x + 8, gns_y + 12, side_w - 14, 8, [120, 235, 255, 255]);
        self.fill_rect(gns_x + 8, gns_y + 26, side_w - 20, 6, [190, 215, 255, 255]);
        self.fill_rect(gns_x + 8, gns_y + 44, side_w - 14, 8, [110, 255, 160, 255]);
        self.fill_rect(gns_x + 8, gns_y + 58, side_w - 20, 6, [190, 215, 255, 255]);
        // Right moving-map screen (black with magenta route line + green aircraft triangle)
        let map_x = gns_x + side_w + 4;
        let map_w = gns_w - side_w - 8;
        self.fill_rect(map_x, gns_y + 4, map_w, gns_h - 8, [6, 10, 16, 255]);
        let mcx = map_x + map_w / 2;
        let mcy = gns_y + gns_h / 2;
        let hdg_r = dr.get("sim/flightmodel/position/psi").to_radians();
        let mx = (mcx as f32 + hdg_r.sin() * (map_w as f32 * 0.35)) as i32;
        let my = (mcy as f32 - hdg_r.cos() * (gns_h as f32 * 0.35)) as i32;
        self.draw_line(mcx, mcy, mx, my, 2, [232, 80, 245, 255]); // Magenta GPS DTK
        self.fill_rect(mcx - 4, mcy - 4, 8, 8, [74, 222, 128, 255]); // Green aircraft marker

        // Red 7-segment LED Radio Frequency display below GNS 430
        let led_y = gns_y + gns_h + 8;
        self.fill_rect(gns_x, led_y, gns_w, 26, [20, 8, 10, 255]);
        for seg in 0..6 {
            let sx = gns_x + 10 + seg * ((gns_w - 20) / 6);
            self.fill_rect(sx, led_y + 6, 12, 14, [245, 42, 42, 255]);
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

    fn set_px(&mut self, x: i32, y: i32, col: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as u32 * self.width + x as u32) * 4) as usize;
        self.frame_rgba[idx..idx + 4].copy_from_slice(&col);
    }

    fn fill_rect(&mut self, x0: i32, y0: i32, w: i32, h: i32, col: [u8; 4]) {
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                self.set_px(x, y, col);
            }
        }
    }

    fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, thickness: i32, col: [u8; 4]) {
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).max(1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let cx = x0 as f32 + (x1 - x0) as f32 * t;
            let cy = y0 as f32 + (y1 - y0) as f32 * t;
            for oy in -thickness..=thickness {
                for ox in -thickness..=thickness {
                    self.set_px(cx as i32 + ox, cy as i32 + oy, col);
                }
            }
        }
    }

    fn draw_gauge_dial(&mut self, cx: i32, cy: i32, r: i32, frac: f32, needle_col: [u8; 4]) {
        let r2 = r * r;
        let inner2 = (r - 5) * (r - 5);
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let col = if d2 >= inner2 {
                        [72, 82, 94, 255]
                    } else {
                        [16, 20, 26, 255]
                    };
                    self.set_px(cx + dx, cy + dy, col);
                }
            }
        }
        // Crisp 12-hour white calibration tick marks & green operating arc
        for tick in 0..12 {
            let a = (tick as f32 / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            let r_in = (r - 12) as f32;
            let r_out = (r - 6) as f32;
            let tc = if (2..=7).contains(&tick) {
                [74, 222, 128, 255]
            } else {
                [220, 228, 236, 255]
            };
            self.draw_line(
                cx + (a.cos() * r_in) as i32,
                cy + (a.sin() * r_in) as i32,
                cx + (a.cos() * r_out) as i32,
                cy + (a.sin() * r_out) as i32,
                1,
                tc,
            );
        }
        // Tick marks
        for t in 0..12 {
            let ang = (-225.0 + (t as f32 / 11.0) * 270.0).to_radians();
            let x0 = cx + (ang.cos() * (r as f32 * 0.72)) as i32;
            let y0 = cy + (ang.sin() * (r as f32 * 0.72)) as i32;
            let x1 = cx + (ang.cos() * (r as f32 * 0.88)) as i32;
            let y1 = cy + (ang.sin() * (r as f32 * 0.88)) as i32;
            self.draw_line(x0, y0, x1, y1, 0, [190, 205, 220, 255]);
        }
        // Live needle
        let ang = (-225.0 + frac * 270.0).to_radians();
        let tx = cx + (ang.cos() * (r as f32 * 0.78)) as i32;
        let ty = cy + (ang.sin() * (r as f32 * 0.78)) as i32;
        self.draw_line(cx, cy, tx, ty, 2, needle_col);
        self.fill_rect(cx - 4, cy - 4, 9, 9, [230, 230, 230, 255]);
    }

    fn draw_attitude_gauge(&mut self, cx: i32, cy: i32, r: i32, pitch_deg: f32, roll_deg: f32) {
        let r2 = r * r;
        let inner2 = (r - 5) * (r - 5);
        let roll = (-roll_deg).to_radians();
        let cos_r = roll.cos();
        let sin_r = roll.sin();
        let pitch_px = (pitch_deg / 30.0).clamp(-1.0, 1.0) * (r as f32 * 0.6);

        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let col = if d2 >= inner2 {
                        [72, 82, 94, 255]
                    } else {
                        let rot_y = (dx as f32) * sin_r + (dy as f32) * cos_r - pitch_px;
                        if rot_y.abs() < 1.8 {
                            [255, 255, 255, 255]
                        } else if rot_y < 0.0 {
                            [42, 122, 205, 255] // Sky blue
                        } else {
                            [130, 86, 48, 255] // Ground brown
                        }
                    };
                    self.set_px(cx + dx, cy + dy, col);
                }
            }
        }
        // Fixed yellow aircraft reference bars
        self.draw_line(cx - 24, cy, cx - 7, cy, 2, [250, 215, 30, 255]);
        self.draw_line(cx + 7, cy, cx + 24, cy, 2, [250, 215, 30, 255]);
    }
}
