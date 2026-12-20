//! OpenXPlane profile configuration (`openxplane.toml`), `scenery_packs.ini` mod catalog,
//! and per-aircraft `liveries/` discovery (openOMSI-style launcher & profile management).

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct PilotLogbook {
    pub total_flight_sec: f32,
    pub total_landings: u32,
    pub max_mach: f32,
    pub max_altitude_ft: f32,
    pub aircraft_flown: u32,
}

/// USB HID Joystick / HOTAS calibration & response curve configuration.
#[derive(Debug, Clone, Copy)]
pub struct JoystickConfig {
    pub enabled: bool,
    pub deadzone: f32,
    /// Exponential response curve (0.0 linear .. 2.0 smooth center)
    pub response_curve: f32,
    pub invert_pitch: bool,
    pub invert_throttle: bool,
}

impl Default for JoystickConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            deadzone: 0.04,
            response_curve: 0.35,
            invert_pitch: false,
            invert_throttle: false,
        }
    }
}

impl JoystickConfig {
    /// Apply deadzone & smooth exponential response curve to a raw axis in `[-1.0, 1.0]`.
    pub fn apply_axis(&self, raw: f32) -> f32 {
        let clamped = raw.clamp(-1.0, 1.0);
        let dz = self.deadzone.clamp(0.0, 0.35);
        let mag = clamped.abs();
        if mag <= dz {
            return 0.0;
        }
        let norm = ((mag - dz) / (1.0 - dz).max(0.01)).clamp(0.0, 1.0);
        let exp = 1.0 + self.response_curve.clamp(0.0, 2.5);
        clamped.signum() * norm.powf(exp)
    }
}

#[derive(Debug, Clone)]
pub struct UserProfile {
    pub profile_name: String,
    pub callsign: String,
    pub xplane_dir: PathBuf,
    pub last_aircraft: String,
    pub last_livery: String,
    pub last_airport: String,
    pub time_of_day_hours: f32,
    pub wind_speed_mps: f32,
    pub wind_from_deg: f32,
    pub audio_muted: bool,
    pub mp_enabled: bool,
    pub mp_bind_addr: String,
    pub mp_peer_addr: String,
    pub auto_hide_menubar: bool,
    pub vatsim_cid: String,
    pub vatsim_server: String,
    pub vatsim_aircraft_icao: String,
    /// Saved 3D cockpit Quick-Look camera slots (`Ctrl+Numpad 0..9`): `[dx, dy, dz, yaw_deg, pitch_deg]`
    pub quick_looks: [[f32; 5]; 10],
    pub logbook: PilotLogbook,
    pub joystick: JoystickConfig,
}

impl Default for UserProfile {
    fn default() -> Self {
        let mut quick_looks = [[0.0f32; 5]; 10];
        // Sensible default X-Plane Quick-Look views (0: Capt, 1: Overhead, 2: Pedestal, 4: Left, 6: Right, 8: Glareshield)
        quick_looks[1] = [0.0, 0.08, 0.0, 0.0, 42.0];
        quick_looks[2] = [0.0, -0.06, 0.0, 0.0, -36.0];
        quick_looks[4] = [-0.04, 0.0, 0.0, -68.0, -4.0];
        quick_looks[6] = [0.04, 0.0, 0.0, 68.0, -4.0];
        quick_looks[8] = [0.0, 0.02, -0.14, 0.0, -10.0];
        Self {
            profile_name: "Default Pilot".to_string(),
            callsign: "N172SP".to_string(),
            xplane_dir: PathBuf::from("."),
            last_aircraft: "Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf".to_string(),
            last_livery: "Default".to_string(),
            last_airport: "KSEA".to_string(),
            time_of_day_hours: 10.5,
            wind_speed_mps: 3.0,
            wind_from_deg: 210.0,
            audio_muted: false,
            mp_enabled: false,
            mp_bind_addr: "0.0.0.0:49050".to_string(),
            mp_peer_addr: "127.0.0.1:49051".to_string(),
            auto_hide_menubar: true,
            vatsim_cid: "1000000".to_string(),
            vatsim_server: "127.0.0.1:6809".to_string(),
            vatsim_aircraft_icao: "B738".to_string(),
            quick_looks,
            logbook: PilotLogbook::default(),
            joystick: JoystickConfig::default(),
        }
    }
}

impl UserProfile {
    pub fn load_or_default(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut p = Self::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((k, v_raw)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v_raw.trim().trim_matches('"');
            match key {
                "profile_name" => p.profile_name = val.to_string(),
                "callsign" => p.callsign = val.to_string(),
                "xplane_dir" => p.xplane_dir = PathBuf::from(val),
                "last_aircraft" => p.last_aircraft = val.to_string(),
                "last_livery" => p.last_livery = val.to_string(),
                "last_airport" => p.last_airport = val.to_string(),
                "time_of_day_hours" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.time_of_day_hours = f.clamp(0.0, 24.0);
                    }
                }
                "wind_speed_mps" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.wind_speed_mps = f.clamp(0.0, 50.0);
                    }
                }
                "wind_from_deg" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.wind_from_deg = f.rem_euclid(360.0);
                    }
                }
                "audio_muted" => p.audio_muted = val == "true",
                "mp_enabled" => p.mp_enabled = val == "true",
                "mp_bind_addr" => p.mp_bind_addr = val.to_string(),
                "mp_peer_addr" => p.mp_peer_addr = val.to_string(),
                "total_flight_sec" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.logbook.total_flight_sec = f.max(0.0);
                    }
                }
                "total_landings" => {
                    if let Ok(n) = val.parse::<u32>() {
                        p.logbook.total_landings = n;
                    }
                }
                "max_mach" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.logbook.max_mach = f.max(0.0);
                    }
                }
                "max_altitude_ft" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.logbook.max_altitude_ft = f.max(0.0);
                    }
                }
                "aircraft_flown" => {
                    if let Ok(n) = val.parse::<u32>() {
                        p.logbook.aircraft_flown = n;
                    }
                }
                "joy_enabled" => p.joystick.enabled = val == "true",
                "joy_deadzone" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.joystick.deadzone = f.clamp(0.0, 0.35);
                    }
                }
                "joy_response_curve" => {
                    if let Ok(f) = val.parse::<f32>() {
                        p.joystick.response_curve = f.clamp(0.0, 2.5);
                    }
                }
                "joy_invert_pitch" => p.joystick.invert_pitch = val == "true",
                "joy_invert_throttle" => p.joystick.invert_throttle = val == "true",
                "auto_hide_menubar" => p.auto_hide_menubar = val == "true",
                "vatsim_cid" => p.vatsim_cid = val.to_string(),
                "vatsim_server" => p.vatsim_server = val.to_string(),
                "vatsim_aircraft_icao" => p.vatsim_aircraft_icao = val.to_string(),
                k if k.starts_with("quick_look_") => {
                    if let Ok(slot) = k["quick_look_".len()..].parse::<usize>() {
                        if slot < 10 {
                            let nums: Vec<f32> = val
                                .split(',')
                                .filter_map(|s| s.trim().parse::<f32>().ok())
                                .collect();
                            if nums.len() == 5 {
                                p.quick_looks[slot] = [nums[0], nums[1], nums[2], nums[3], nums[4]];
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        p
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut ql_lines = String::new();
        for (i, q) in self.quick_looks.iter().enumerate() {
            ql_lines.push_str(&format!(
                "quick_look_{i} = \"{:.3},{:.3},{:.3},{:.1},{:.1}\"\n",
                q[0], q[1], q[2], q[3], q[4]
            ));
        }
        let content = format!(
            "# OpenXPlane User Profile\n\
             [profile]\n\
             profile_name = \"{}\"\n\
             callsign = \"{}\"\n\
             xplane_dir = \"{}\"\n\
             last_aircraft = \"{}\"\n\
             last_livery = \"{}\"\n\
             last_airport = \"{}\"\n\
             time_of_day_hours = {:.2}\n\
             wind_speed_mps = {:.2}\n\
             wind_from_deg = {:.1}\n\
             audio_muted = {}\n\
             mp_enabled = {}\n\
             mp_bind_addr = \"{}\"\n\
             mp_peer_addr = \"{}\"\n\
             auto_hide_menubar = {}\n\
             vatsim_cid = \"{}\"\n\
             vatsim_server = \"{}\"\n\
             vatsim_aircraft_icao = \"{}\"\n\
             \n\
             [logbook]\n\
             total_flight_sec = {:.1}\n\
             total_landings = {}\n\
             max_mach = {:.2}\n\
             max_altitude_ft = {:.0}\n\
             aircraft_flown = {}\n\
             \n\
             [joystick]\n\
             joy_enabled = {}\n\
             joy_deadzone = {:.3}\n\
             joy_response_curve = {:.3}\n\
             joy_invert_pitch = {}\n\
             joy_invert_throttle = {}\n\
             \n\
             [quick_looks]\n\
             {}",
            self.profile_name,
            self.callsign,
            self.xplane_dir.display(),
            self.last_aircraft,
            self.last_livery,
            self.last_airport,
            self.time_of_day_hours,
            self.wind_speed_mps,
            self.wind_from_deg,
            self.audio_muted,
            self.mp_enabled,
            self.mp_bind_addr,
            self.mp_peer_addr,
            self.auto_hide_menubar,
            self.vatsim_cid,
            self.vatsim_server,
            self.vatsim_aircraft_icao,
            self.logbook.total_flight_sec,
            self.logbook.total_landings,
            self.logbook.max_mach,
            self.logbook.max_altitude_ft,
            self.logbook.aircraft_flown,
            self.joystick.enabled,
            self.joystick.deadzone,
            self.joystick.response_curve,
            self.joystick.invert_pitch,
            self.joystick.invert_throttle,
            ql_lines,
        );
        fs::write(path, content)
    }
}

#[derive(Debug, Clone)]
pub struct SceneryPackEntry {
    pub path: String,
    pub enabled: bool,
}

/// Parse `<xplane_dir>/Custom Scenery/scenery_packs.ini` preserving X-Plane load priority.
pub fn load_scenery_packs(xplane_dir: &Path) -> Vec<SceneryPackEntry> {
    let ini_path = xplane_dir.join("Custom Scenery/scenery_packs.ini");
    let Ok(text) = fs::read_to_string(&ini_path) else {
        return Vec::new();
    };
    let mut packs = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("SCENERY_PACK ") {
            packs.push(SceneryPackEntry {
                path: rest.trim().to_string(),
                enabled: true,
            });
        } else if let Some(rest) = line.strip_prefix("SCENERY_PACK_DISABLED ") {
            packs.push(SceneryPackEntry {
                path: rest.trim().to_string(),
                enabled: false,
            });
        }
    }
    packs
}

/// Save modified `scenery_packs.ini` back to `<xplane_dir>/Custom Scenery/scenery_packs.ini`.
pub fn save_scenery_packs(xplane_dir: &Path, packs: &[SceneryPackEntry]) -> std::io::Result<()> {
    let ini_path = xplane_dir.join("Custom Scenery/scenery_packs.ini");
    let mut out = String::from("I\n1000 Version\nSCENERY\n\n");
    for p in packs {
        if p.enabled {
            out.push_str(&format!("SCENERY_PACK {}\n", p.path));
        } else {
            out.push_str(&format!("SCENERY_PACK_DISABLED {}\n", p.path));
        }
    }
    fs::write(ini_path, out)
}

/// Discover available liveries in `<aircraft_dir>/liveries/`.
pub fn discover_liveries(aircraft_dir: &Path) -> Vec<String> {
    let mut liveries = vec!["Default".to_string()];
    let liv_dir = aircraft_dir.join("liveries");
    if let Ok(entries) = fs::read_dir(&liv_dir) {
        let mut extra = Vec::new();
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                if let Some(name) = entry.file_name().to_str() {
                    if !name.starts_with('.') {
                        extra.push(name.to_string());
                    }
                }
            }
        }
        extra.sort();
        liveries.extend(extra);
    }
    liveries
}

/// Single telemetry row for X-Plane `.fdr` (Flight Data Recorder) export.
#[derive(Debug, Clone, Copy)]
pub struct FdrSample {
    pub time_sec: f32,
    pub alt_ft_msl: f32,
    pub ias_kts: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub heading_deg: f32,
    pub vsi_fpm: f32,
}

/// Export recorded flight frames to an X-Plane-compatible `.fdr` Flight Data Recorder file.
pub fn export_fdr_file(
    path: &Path,
    aircraft_path: &str,
    samples: &[FdrSample],
) -> std::io::Result<()> {
    let mut out = String::with_capacity(samples.len() * 72 + 256);
    out.push_str("A\n2\n");
    out.push_str(&format!("ACFT,{aircraft_path}\n"));
    out.push_str("COMM,OpenXPlane Flight Data Recorder Export\n");
    for s in samples {
        out.push_str(&format!(
            "DATA,{:.2},{:.1},{:.1},{:.2},{:.2},{:.1},{:.0}\n",
            s.time_sec, s.alt_ft_msl, s.ias_kts, s.pitch_deg, s.roll_deg, s.heading_deg, s.vsi_fpm
        ));
    }
    fs::write(path, out)
}

/// Complete 6-DOF flight situation snapshot (`.sit`) for Save/Load Situation.
#[derive(Debug, Clone)]
pub struct FlightSituation {
    pub airport_icao: String,
    pub pos_xyz: [f32; 3],
    pub quat_xyzw: [f32; 4],
    pub vel_xyz: [f32; 3],
    pub fuel_kg: f32,
    pub time_of_day_hours: f32,
    pub wind_speed_mps: f32,
    pub wind_from_deg: f32,
    pub gear_down: bool,
    pub flaps: f32,
}

impl FlightSituation {
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let content = format!(
            "# OpenXPlane Flight Situation Snapshot (.sit)\n\
             airport_icao = \"{}\"\n\
             pos_x = {:.3}\n\
             pos_y = {:.3}\n\
             pos_z = {:.3}\n\
             quat_x = {:.6}\n\
             quat_y = {:.6}\n\
             quat_z = {:.6}\n\
             quat_w = {:.6}\n\
             vel_x = {:.3}\n\
             vel_y = {:.3}\n\
             vel_z = {:.3}\n\
             fuel_kg = {:.2}\n\
             time_of_day_hours = {:.2}\n\
             wind_speed_mps = {:.2}\n\
             wind_from_deg = {:.1}\n\
             gear_down = {}\n\
             flaps = {:.3}\n",
            self.airport_icao,
            self.pos_xyz[0],
            self.pos_xyz[1],
            self.pos_xyz[2],
            self.quat_xyzw[0],
            self.quat_xyzw[1],
            self.quat_xyzw[2],
            self.quat_xyzw[3],
            self.vel_xyz[0],
            self.vel_xyz[1],
            self.vel_xyz[2],
            self.fuel_kg,
            self.time_of_day_hours,
            self.wind_speed_mps,
            self.wind_from_deg,
            self.gear_down,
            self.flaps,
        );
        fs::write(path, content)
    }

    pub fn load(path: &Path) -> std::io::Result<Self> {
        let text = fs::read_to_string(path)?;
        let mut s = Self {
            airport_icao: "KSEA".to_string(),
            pos_xyz: [0.0; 3],
            quat_xyzw: [0.0, 0.0, 0.0, 1.0],
            vel_xyz: [0.0; 3],
            fuel_kg: 100.0,
            time_of_day_hours: 10.5,
            wind_speed_mps: 3.0,
            wind_from_deg: 210.0,
            gear_down: true,
            flaps: 0.0,
        };
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v_raw)) = line.split_once('=') else {
                continue;
            };
            let val = v_raw.trim().trim_matches('"');
            match k.trim() {
                "airport_icao" => s.airport_icao = val.to_string(),
                "pos_x" => if let Ok(f) = val.parse() { s.pos_xyz[0] = f; },
                "pos_y" => if let Ok(f) = val.parse() { s.pos_xyz[1] = f; },
                "pos_z" => if let Ok(f) = val.parse() { s.pos_xyz[2] = f; },
                "quat_x" => if let Ok(f) = val.parse() { s.quat_xyzw[0] = f; },
                "quat_y" => if let Ok(f) = val.parse() { s.quat_xyzw[1] = f; },
                "quat_z" => if let Ok(f) = val.parse() { s.quat_xyzw[2] = f; },
                "quat_w" => if let Ok(f) = val.parse() { s.quat_xyzw[3] = f; },
                "vel_x" => if let Ok(f) = val.parse() { s.vel_xyz[0] = f; },
                "vel_y" => if let Ok(f) = val.parse() { s.vel_xyz[1] = f; },
                "vel_z" => if let Ok(f) = val.parse() { s.vel_xyz[2] = f; },
                "fuel_kg" => if let Ok(f) = val.parse() { s.fuel_kg = f; },
                "time_of_day_hours" => if let Ok(f) = val.parse() { s.time_of_day_hours = f; },
                "wind_speed_mps" => if let Ok(f) = val.parse() { s.wind_speed_mps = f; },
                "wind_from_deg" => if let Ok(f) = val.parse() { s.wind_from_deg = f; },
                "gear_down" => s.gear_down = val == "true",
                "flaps" => if let Ok(f) = val.parse() { s.flaps = f; },
                _ => {}
            }
        }
        Ok(s)
    }
}

/// Sample `(aoa_deg, cl, cd)` over `-12°..+18°` for the 1:1 X-Plane Airfoil Polar (`NACA 2412`) inspector.
pub fn sample_naca2412_polar(steps: usize) -> Vec<(f32, f32, f32)> {
    let n = steps.max(4);
    (0..=n)
        .map(|i| {
            let aoa = -12.0 + 30.0 * (i as f32 / n as f32);
            let cl_lin = 0.24 + 0.105 * aoa;
            let cl = if aoa > 13.5 {
                let stall = (aoa - 13.5) * 0.18;
                (cl_lin - stall * stall * 2.2).max(0.75)
            } else {
                cl_lin.clamp(-1.05, 1.62)
            };
            let cd = 0.008 + 0.00055 * (aoa - 1.5).powi(2) + if aoa > 13.5 { (aoa - 13.5) * 0.032 } else { 0.0 };
            (aoa, cl, cd)
        })
        .collect()
}

/// ISA lapse-rate temperature (°C) at `alt_ft` (clamped at tropopause 36,089 ft).
pub fn isa_temp_c_at_alt_ft(alt_ft: f32, sea_level_c: f32) -> f32 {
    let clamped = alt_ft.clamp(0.0, 36_089.0);
    sea_level_c - (clamped / 1000.0) * 1.98
}

/// Convert barometric altimeter setting from inches of mercury (`inHg`) to hectopascals (`hPa`/`mb`).
pub fn qnh_inhg_to_hpa(inhg: f32) -> f32 {
    inhg * 33.8639
}

/// Sample `steps + 1` points `(x, y)` in `[-1.0, 1.0]` for the 1:1 X-Plane 11 Joystick Response Curve graph.
pub fn sample_joystick_curve(cfg: &JoystickConfig, steps: usize) -> Vec<(f32, f32)> {
    let n = steps.max(2);
    (0..=n)
        .map(|i| {
            let x = -1.0 + 2.0 * (i as f32 / n as f32);
            (x, cfg.apply_axis(x))
        })
        .collect()
}

/// Format a Replay Timeline timestamp (`MM:SS.d`) matching X-Plane 10/11 Replay Scrubber HUD.
pub fn format_replay_timecode(sec: f32) -> String {
    let clamped = sec.max(0.0);
    let mins = (clamped / 60.0).floor() as u32;
    let rem = clamped - (mins as f32) * 60.0;
    format!("{mins:02}:{rem:04.1}")
}

/// Discover the real X-Plane 10/11 aircraft thumbnail icon (`*_icon11.png` / `*_icon.png`) for an `.acf` file.
pub fn discover_aircraft_icon(acf_path: &Path) -> Option<PathBuf> {
    let dir = acf_path.parent()?;
    let stem = acf_path.file_stem()?.to_str()?;
    for suffix in ["_icon11.png", "_icon11_thumb.png", "_icon.png"] {
        let cand = dir.join(format!("{stem}{suffix}"));
        if cand.is_file() {
            return Some(cand);
        }
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                let lower = name.to_ascii_lowercase();
                if lower.contains("_icon") && lower.ends_with(".png") {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Compute the 3 world-space XZ vertices of an X-Plane 10/11 ILS Localizer Feather Cone
/// extending outward from a runway threshold along the approach back-course.
pub fn compute_ils_feather_polygon(
    thresh_x: f32,
    thresh_z: f32,
    heading_rad: f32,
    length_m: f32,
    half_angle_deg: f32,
) -> [(f32, f32); 3] {
    let back_hdg = heading_rad + std::f32::consts::PI;
    let half_rad = half_angle_deg.to_radians();
    let p_left = (
        thresh_x + (back_hdg - half_rad).sin() * length_m,
        thresh_z - (back_hdg - half_rad).cos() * length_m,
    );
    let p_right = (
        thresh_x + (back_hdg + half_rad).sin() * length_m,
        thresh_z - (back_hdg + half_rad).cos() * length_m,
    );
    [(thresh_x, thresh_z), p_left, p_right]
}

/// State of the 1:1 X-Plane 10/11 Pop-Out Garmin GNS 530 GPS/NAV/COM Avionics Unit.
#[derive(Debug, Clone)]
pub struct Gns530State {
    pub com_active_mhz: f32,
    pub com_stby_mhz: f32,
    pub vloc_active_mhz: f32,
    pub vloc_stby_mhz: f32,
    pub cdi_gps: bool,
    pub range_nm: f32,
}

impl Default for Gns530State {
    fn default() -> Self {
        Self {
            com_active_mhz: 119.90,
            com_stby_mhz: 121.70,
            vloc_active_mhz: 110.30,
            vloc_stby_mhz: 116.80,
            cdi_gps: true,
            range_nm: 10.0,
        }
    }
}

impl Gns530State {
    pub fn swap_com(&mut self) {
        std::mem::swap(&mut self.com_active_mhz, &mut self.com_stby_mhz);
    }

    pub fn swap_vloc(&mut self) {
        std::mem::swap(&mut self.vloc_active_mhz, &mut self.vloc_stby_mhz);
    }

    pub fn toggle_cdi(&mut self) {
        self.cdi_gps = !self.cdi_gps;
    }
}

/// Format GNS 530 Estimated Time Enroute (`MM:SS`) from distance in NM and groundspeed in knots.
pub fn format_ete_mmss(dist_nm: f32, gs_kts: f32) -> String {
    if dist_nm <= 0.0 || gs_kts < 5.0 {
        return "--:--".to_string();
    }
    let total_sec = ((dist_nm / gs_kts) * 3600.0).round() as u32;
    let mins = (total_sec / 60).min(99);
    let secs = total_sec % 60;
    format!("{mins:02}:{secs:02}")
}

/// Active display page on the 1:1 X-Plane 10/11 Pop-Out Boeing FMC / CDU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FmcCduPage {
    Legs,
    InitRef,
    Prog,
}

/// State of the 1:1 X-Plane 10/11 Pop-Out Boeing 737/747 FMC / CDU.
#[derive(Debug, Clone)]
pub struct FmcCduState {
    pub page: FmcCduPage,
    pub scratchpad: String,
    pub exec_lit: bool,
    pub cruise_fl: u16,
    pub cost_index: u16,
}

impl Default for FmcCduState {
    fn default() -> Self {
        Self {
            page: FmcCduPage::Legs,
            scratchpad: String::new(),
            exec_lit: true,
            cruise_fl: 340,
            cost_index: 42,
        }
    }
}

impl FmcCduState {
    pub fn set_page(&mut self, page: FmcCduPage) {
        self.page = page;
    }

    pub fn push_scratch(&mut self, s: &str) {
        self.scratchpad.push_str(s);
        self.exec_lit = true;
    }

    pub fn clear_scratch(&mut self) {
        self.scratchpad.clear();
    }

    pub fn press_exec(&mut self) {
        self.exec_lit = false;
        self.scratchpad.clear();
    }
}

/// State of the 1:1 X-Plane 11 Pop-Out Garmin G1000 Primary Flight Display (PFD).
#[derive(Debug, Clone)]
pub struct G1000PfdState {
    pub selected_hdg_deg: f32,
    pub selected_alt_ft: f32,
    pub selected_ias_kts: f32,
    pub baro_inhg: f32,
    pub ap_engaged: bool,
    pub fd_engaged: bool,
}

impl Default for G1000PfdState {
    fn default() -> Self {
        Self {
            selected_hdg_deg: 210.0,
            selected_alt_ft: 3500.0,
            selected_ias_kts: 105.0,
            baro_inhg: 29.92,
            ap_engaged: true,
            fd_engaged: true,
        }
    }
}

impl G1000PfdState {
    pub fn step_heading(&mut self, delta_deg: f32) {
        self.selected_hdg_deg = (self.selected_hdg_deg + delta_deg).rem_euclid(360.0);
    }

    pub fn step_altitude(&mut self, delta_ft: f32) {
        self.selected_alt_ft = (self.selected_alt_ft + delta_ft).clamp(0.0, 45_000.0);
    }

    pub fn altitude_capture_armed(&self, current_alt_ft: f32) -> bool {
        (self.selected_alt_ft - current_alt_ft).abs() <= 250.0
    }
}

/// The 7 horizontal tabs of the 1:1 X-Plane 11 Unified Settings Modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xp11SettingsTab {
    General,
    Sound,
    Graphics,
    Network,
    DataOutput,
    Joystick,
    Keyboard,
}

impl Xp11SettingsTab {
    pub const ALL: [Xp11SettingsTab; 7] = [
        Xp11SettingsTab::General,
        Xp11SettingsTab::Sound,
        Xp11SettingsTab::Graphics,
        Xp11SettingsTab::Network,
        Xp11SettingsTab::DataOutput,
        Xp11SettingsTab::Joystick,
        Xp11SettingsTab::Keyboard,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Xp11SettingsTab::General => "General",
            Xp11SettingsTab::Sound => "Sound",
            Xp11SettingsTab::Graphics => "Graphics",
            Xp11SettingsTab::Network => "Network",
            Xp11SettingsTab::DataOutput => "Data Output",
            Xp11SettingsTab::Joystick => "Joystick",
            Xp11SettingsTab::Keyboard => "Keyboard",
        }
    }
}

/// One row of the 1:1 X-Plane 11 `Settings → Data Output` 4-column telemetry matrix.
#[derive(Debug, Clone)]
pub struct DataOutputRow {
    pub index: u16,
    pub name: &'static str,
    pub show_in_cockpit: bool,
    pub disk_file: bool,
    pub graph: bool,
    pub udp: bool,
}

/// State of the 1:1 X-Plane 11 Unified 7-Tab Settings Modal.
#[derive(Debug, Clone)]
pub struct Xp11SettingsState {
    pub active_tab: Xp11SettingsTab,
    pub visual_effects: u8,
    pub texture_quality: u8,
    pub antialiasing: u8,
    pub world_objects: u8,
    pub reflection_detail: u8,
    pub draw_scenery_shadows: bool,
    pub draw_parked_aircraft: bool,
    pub lateral_fov_deg: f32,
    pub master_volume: f32,
    pub data_output_filter: String,
    pub data_output_rows: Vec<DataOutputRow>,
}

impl Default for Xp11SettingsState {
    fn default() -> Self {
        Self {
            active_tab: Xp11SettingsTab::Graphics,
            visual_effects: 4,      // High (HDR)
            texture_quality: 4,     // High
            antialiasing: 2,        // 4x SSAA+FXAA
            world_objects: 3,       // High
            reflection_detail: 2,   // Medium
            draw_scenery_shadows: true,
            draw_parked_aircraft: true,
            lateral_fov_deg: 68.0,
            master_volume: 0.85,
            data_output_filter: String::new(),
            data_output_rows: vec![
                DataOutputRow { index: 0, name: "Frame rate", show_in_cockpit: true, disk_file: false, graph: true, udp: false },
                DataOutputRow { index: 3, name: "Speeds (Vind, Vtrue, Vgnd)", show_in_cockpit: true, disk_file: true, graph: false, udp: false },
                DataOutputRow { index: 4, name: "Mach, VVI, G-load", show_in_cockpit: true, disk_file: false, graph: false, udp: false },
                DataOutputRow { index: 17, name: "Pitch, roll, & headings", show_in_cockpit: true, disk_file: true, graph: false, udp: true },
                DataOutputRow { index: 20, name: "Latitude, longitude, & altitude", show_in_cockpit: true, disk_file: true, graph: false, udp: true },
                DataOutputRow { index: 21, name: "Loc, vel, dist traveled", show_in_cockpit: false, disk_file: false, graph: false, udp: false },
                DataOutputRow { index: 37, name: "Engine N1 / RPM", show_in_cockpit: true, disk_file: false, graph: true, udp: false },
                DataOutputRow { index: 45, name: "Fuel flow & EGT", show_in_cockpit: false, disk_file: false, graph: false, udp: false },
                DataOutputRow { index: 62, name: "Fuel weights & CG", show_in_cockpit: false, disk_file: false, graph: false, udp: false },
                DataOutputRow { index: 132, name: "Atmosphere: weather & wind", show_in_cockpit: false, disk_file: false, graph: false, udp: false },
            ],
        }
    }
}

/// Compute live indicated airspeed in knots, falling back to velocity magnitude when FDM IAS is unset.
pub fn live_ias_knots(indicated_kts: f32, vel_mps: f32) -> f32 {
    if indicated_kts > 0.5 {
        indicated_kts
    } else {
        (vel_mps * 1.943_844).max(0.0)
    }
}

/// Authentic X-Plane 10 classic UI palette sampled directly from `Resources/bitmaps/interface.png`.
pub const XP10_METAL_BG: [u8; 3] = [56, 61, 68];
pub const XP10_METAL_PANEL: [u8; 3] = [70, 76, 84];
pub const XP10_GREEN_BTN: [u8; 3] = [63, 185, 73];
pub const XP10_GLASS_HELP: [u8; 3] = [102, 240, 255];

/// State of the authentic 1:1 X-Plane 10 `QuickFlight Setup` startup dialog.
#[derive(Debug, Clone)]
pub struct Xp10QuickFlightState {
    pub weather_col: usize,
    pub time_col: usize,
    pub airport_icao: String,
    pub aircraft_name: String,
}

impl Default for Xp10QuickFlightState {
    fn default() -> Self {
        Self {
            weather_col: 1, // Scattered clouds
            time_col: 1,    // Sunset / Golden Afternoon
            airport_icao: "KSEA".to_string(),
            aircraft_name: "Cessna 172SP Skyhawk".to_string(),
        }
    }
}

impl Xp10QuickFlightState {
    pub fn time_of_day_hours(&self) -> f32 {
        match self.time_col % 4 {
            0 => 9.5,  // Morning
            1 => 17.5, // Sunset
            2 => 19.2, // Dusk
            _ => 22.0, // Night
        }
    }

    pub fn weather_label(&self) -> &'static str {
        match self.weather_col % 4 {
            0 => "CAVOK (Clear)",
            1 => "Scattered",
            2 => "Overcast",
            _ => "Stormy",
        }
    }

    pub fn time_label(&self) -> &'static str {
        match self.time_col % 4 {
            0 => "Morning (09:30)",
            1 => "Sunset (17:30)",
            2 => "Dusk (19:12)",
            _ => "Night (22:00)",
        }
    }
}

/// Compute exact normalized UV coordinates `([u0, v0], [u1, v1])` for tile `(row, col)`
/// inside X-Plane 10's `Resources/bitmaps/qflite.png` (`512x512`, 3x4 grid at `x=0..405`, `y=58..512`).
pub fn qflite_tile_uv(row: usize, col: usize) -> ([f32; 2], [f32; 2]) {
    let r = row.min(2) as f32;
    let c = col.min(3) as f32;
    let u_span = 405.0 / 512.0;
    let v_start = 58.0 / 512.0;
    let v_span = (512.0 - 58.0) / 512.0;
    let du = u_span / 4.0;
    let dv = v_span / 3.0;
    let pad = 0.004;
    let u0 = c * du + pad;
    let u1 = (c + 1.0) * du - pad;
    let v0 = v_start + r * dv + pad;
    let v1 = v_start + (r + 1.0) * dv - pad;
    ([u0, v0], [u1, v1])
}

/// Complete 1:1 X-Plane 10 Garmin GNS 430 / GNS 530 unit state (instantiated independently for Unit 1 `g430n1` and Unit 2 `g430n2`).
/// Handles all 48 authentic X-Plane 10 3D cockpit manipulator commands (`sim/GPS/g430n1_*` and `sim/GPS/g430n2_*`).
#[derive(Debug, Clone)]
pub struct Xp10GarminUnitState {
    pub com_active_10khz: i32,
    pub com_stby_10khz: i32,
    pub nav_active_10khz: i32,
    pub nav_stby_10khz: i32,
    /// `false` = cyan tuning box on COM standby; `true` = cyan tuning box on VLOC/NAV standby (`nav_com_tog`).
    pub tune_nav_selected: bool,
    /// `true` = GPS CDI source; `false` = VLOC CDI source.
    pub cdi_gps: bool,
    pub obs_mode: bool,
    /// `0=NAV1 CDI`, `1=NAV2 Moving Map`, `2=FPL`, `3=NRST`, `4=DIRECT-TO`, `5=PROC`, `6=VNAV`, `7=MSG`
    pub page: u8,
    pub prev_page: u8,
    pub range_nm: f32,
    pub cursor_active: bool,
    pub direct_to_idx: usize,
    pub active_direct_to: Option<String>,
    pub proc_selected_idx: usize,
}

impl Xp10GarminUnitState {
    pub fn unit1_default() -> Self {
        Self {
            com_active_10khz: 11990,
            com_stby_10khz: 12170,
            nav_active_10khz: 11030,
            nav_stby_10khz: 11680,
            tune_nav_selected: false,
            cdi_gps: true,
            obs_mode: false,
            page: 1,
            prev_page: 1,
            range_nm: 10.0,
            cursor_active: false,
            direct_to_idx: 0,
            active_direct_to: None,
            proc_selected_idx: 0,
        }
    }

    pub fn unit2_default() -> Self {
        Self {
            com_active_10khz: 12040,
            com_stby_10khz: 12800,
            nav_active_10khz: 11340,
            nav_stby_10khz: 11720,
            tune_nav_selected: false,
            cdi_gps: true,
            obs_mode: false,
            page: 2,
            prev_page: 2,
            range_nm: 10.0,
            cursor_active: false,
            direct_to_idx: 0,
            active_direct_to: None,
            proc_selected_idx: 0,
        }
    }

    /// Execute any of the 24 authentic X-Plane 10 `sim/GPS/g430n{1,2}_*` commands on this unit (`unit == 1` or `2`).
    pub fn execute_command(&mut self, unit: u8, cmd: &str, waypoints: &[&str]) -> bool {
        let prefix = if unit == 2 {
            "sim/GPS/g430n2_"
        } else {
            "sim/GPS/g430n1_"
        };
        let Some(action) = cmd.strip_prefix(prefix) else {
            return false;
        };
        let wpt_count = waypoints.len().max(1);
        match action {
            "com_ff" => std::mem::swap(&mut self.com_active_10khz, &mut self.com_stby_10khz),
            "nav_ff" => std::mem::swap(&mut self.nav_active_10khz, &mut self.nav_stby_10khz),
            "nav_com_tog" => self.tune_nav_selected = !self.tune_nav_selected,
            "coarse_up" => {
                if self.tune_nav_selected {
                    self.nav_stby_10khz = (self.nav_stby_10khz + 100).clamp(10800, 11795);
                } else {
                    self.com_stby_10khz = (self.com_stby_10khz + 100).clamp(11800, 13697);
                }
            }
            "coarse_down" => {
                if self.tune_nav_selected {
                    self.nav_stby_10khz = (self.nav_stby_10khz - 100).clamp(10800, 11795);
                } else {
                    self.com_stby_10khz = (self.com_stby_10khz - 100).clamp(11800, 13697);
                }
            }
            "fine_up" => {
                if self.tune_nav_selected {
                    self.nav_stby_10khz = (self.nav_stby_10khz + 5).clamp(10800, 11795);
                } else {
                    self.com_stby_10khz = (self.com_stby_10khz + 5).clamp(11800, 13697);
                }
            }
            "fine_down" => {
                if self.tune_nav_selected {
                    self.nav_stby_10khz = (self.nav_stby_10khz - 5).clamp(10800, 11795);
                } else {
                    self.com_stby_10khz = (self.com_stby_10khz - 5).clamp(11800, 13697);
                }
            }
            "cdi" => self.cdi_gps = !self.cdi_gps,
            "obs" => self.obs_mode = !self.obs_mode,
            "zoom_in" => self.range_nm = (self.range_nm * 0.5).clamp(2.0, 100.0),
            "zoom_out" => self.range_nm = (self.range_nm * 2.0).clamp(2.0, 100.0),
            "cursor" => self.cursor_active = !self.cursor_active,
            "direct" => {
                if self.page != 4 {
                    self.prev_page = self.page;
                }
                self.page = 4;
                self.cursor_active = true;
            }
            "proc" => {
                if self.page != 5 {
                    self.prev_page = self.page;
                }
                self.page = 5;
            }
            "vnav" => {
                if self.page != 6 {
                    self.prev_page = self.page;
                }
                self.page = 6;
            }
            "msg" => {
                if self.page != 7 {
                    self.prev_page = self.page;
                }
                self.page = 7;
            }
            "fpl" => {
                self.prev_page = self.page;
                self.page = 2;
            }
            "menu" => {
                self.cursor_active = !self.cursor_active;
            }
            "clr" => {
                self.cursor_active = false;
                if self.page >= 4 {
                    self.page = self.prev_page.min(3);
                } else {
                    self.page = 1;
                }
            }
            "ent" => {
                if self.page == 4 {
                    let ident = waypoints
                        .get(self.direct_to_idx % wpt_count)
                        .copied()
                        .unwrap_or("KPAE");
                    self.active_direct_to = Some(ident.to_string());
                    self.cursor_active = false;
                    self.page = 1; // Jump to Moving Map showing live Direct-To leg!
                } else if self.page == 5 {
                    self.cursor_active = false;
                    self.page = 2; // Load approach into FPL
                }
            }
            "page_up" | "chapter_up" => {
                if self.page == 4 {
                    self.direct_to_idx = (self.direct_to_idx + 1) % wpt_count;
                } else if self.page == 5 {
                    self.proc_selected_idx = (self.proc_selected_idx + 1) % 3;
                } else {
                    self.page = (self.page + 1) % 4;
                }
            }
            "page_dn" | "chapter_dn" => {
                if self.page == 4 {
                    self.direct_to_idx = (self.direct_to_idx + wpt_count - 1) % wpt_count;
                } else if self.page == 5 {
                    self.proc_selected_idx = (self.proc_selected_idx + 2) % 3;
                } else {
                    self.page = (self.page + 3) % 4;
                }
            }
            _ => return false,
        }
        true
    }
}

/// 1:1 X-Plane 10 Equipment Failure mode per subsystem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Xp10FailureMode {
    AlwaysWorking,
    Failed,
    FailAtSpeed(f32),
    FailAtTime(f32),
}

impl Xp10FailureMode {
    pub fn label(&self) -> String {
        match *self {
            Self::AlwaysWorking => "Always Working".to_string(),
            Self::Failed => "INOP / Failed".to_string(),
            Self::FailAtSpeed(kts) => format!("Fail at {:.0} kt", kts),
            Self::FailAtTime(sec) => format!("Fail at {:.0} s", sec),
        }
    }

    pub fn cycle_next(&self) -> Self {
        match *self {
            Self::AlwaysWorking => Self::Failed,
            Self::Failed => Self::FailAtSpeed(85.0),
            Self::FailAtSpeed(_) => Self::FailAtTime(30.0),
            Self::FailAtTime(_) => Self::AlwaysWorking,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Xp10FailureItem {
    pub id: &'static str,
    pub tab: usize, // 0=Engines, 1=Instruments, 2=Systems, 3=World
    pub label: &'static str,
    pub mode: Xp10FailureMode,
}

/// Complete 1:1 X-Plane 10 Tabbed Equipment Failures Matrix (`Engines / Instruments / Systems / World`).
#[derive(Debug, Clone)]
pub struct Xp10FailureMatrix {
    pub active_tab: usize,
    pub mtbf_hours: f32,
    pub global_random_enabled: bool,
    pub items: Vec<Xp10FailureItem>,
}

impl Default for Xp10FailureMatrix {
    fn default() -> Self {
        Self {
            active_tab: 0,
            mtbf_hours: 1000.0,
            global_random_enabled: false,
            items: vec![
                Xp10FailureItem { id: "eng_1_fail", tab: 0, label: "Engine 1 Failure (Total Loss)", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "eng_1_fire", tab: 0, label: "Engine 1 Fire / Overheat", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "eng_2_fail", tab: 0, label: "Engine 2 Failure (Asymmetric)", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "bird_strike", tab: 0, label: "Bird Strike (Intake / Windshield)", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "vac_pump", tab: 1, label: "Vacuum Pump Failure (AI / DG)", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "pitot_block", tab: 1, label: "Pitot Tube Blockage / Icing", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "static_block", tab: 1, label: "Static Port Blockage", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "g430_fail", tab: 1, label: "GPS / Garmin 430-530 Failure", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "elec_bus", tab: 2, label: "Electrical Bus 1 / Alternator", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "gear_jam", tab: 2, label: "Landing Gear Actuator Jam", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "flap_jam", tab: 2, label: "Flap Actuator Asymmetric Jam", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "hyd_leak", tab: 2, label: "Hydraulic System Pressure Loss", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "microburst", tab: 3, label: "Microburst / Windshear Event", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "airframe_ice", tab: 3, label: "Severe Airframe / Wing Icing", mode: Xp10FailureMode::AlwaysWorking },
                Xp10FailureItem { id: "tire_blow", tab: 3, label: "Main Landing Gear Tire Blowout", mode: Xp10FailureMode::AlwaysWorking },
            ],
        }
    }
}

impl Xp10FailureMatrix {
    pub const TAB_NAMES: [&'static str; 4] = ["Engines", "Instruments", "Systems", "World"];

    pub fn evaluate(&mut self, ias_kts: f32, elapsed_sec: f32) {
        for item in &mut self.items {
            match item.mode {
                Xp10FailureMode::FailAtSpeed(v) if ias_kts >= v => item.mode = Xp10FailureMode::Failed,
                Xp10FailureMode::FailAtTime(t) if elapsed_sec >= t => item.mode = Xp10FailureMode::Failed,
                _ => {}
            }
        }
    }

    pub fn is_failed(&self, id: &str) -> bool {
        self.items
            .iter()
            .find(|i| i.id == id)
            .map(|i| matches!(i.mode, Xp10FailureMode::Failed))
            .unwrap_or(false)
    }

    pub fn set_mode(&mut self, id: &str, mode: Xp10FailureMode) {
        if let Some(it) = self.items.iter_mut().find(|i| i.id == id) {
            it.mode = mode;
        }
    }

    pub fn count_failed(&self) -> usize {
        self.items.iter().filter(|i| matches!(i.mode, Xp10FailureMode::Failed)).count()
    }

    pub fn fix_all(&mut self) {
        for item in &mut self.items {
            item.mode = Xp10FailureMode::AlwaysWorking;
        }
    }
}

/// 1:1 X-Plane 10 Weight & Balance and Fuel state (CG envelope in inches, per-tank fuel & MTOW check).
#[derive(Debug, Clone)]
pub struct Xp10WeightBalanceState {
    pub empty_kg: f32,
    pub mtow_kg: f32,
    pub payload_kg: f32,
    pub cg_offset_in: f32, // -12.0 (FWD) .. +12.0 (AFT)
    pub fuel_left_kg: f32,
    pub fuel_right_kg: f32,
    pub fuel_center_kg: f32,
    pub tank_cap_kg: f32,
}

impl Default for Xp10WeightBalanceState {
    fn default() -> Self {
        Self {
            empty_kg: 760.0,
            mtow_kg: 1157.0,
            payload_kg: 165.0,
            cg_offset_in: 0.4,
            fuel_left_kg: 68.0,
            fuel_right_kg: 68.0,
            fuel_center_kg: 0.0,
            tank_cap_kg: 90.0,
        }
    }
}

impl Xp10WeightBalanceState {
    pub fn total_fuel_kg(&self) -> f32 {
        self.fuel_left_kg + self.fuel_right_kg + self.fuel_center_kg
    }

    pub fn total_weight_kg(&self) -> f32 {
        self.empty_kg + self.payload_kg + self.total_fuel_kg()
    }

    pub fn is_overweight(&self) -> bool {
        self.total_weight_kg() > self.mtow_kg
    }

    /// Normalized CG position `0.0` (full FWD `-12 in`) .. `1.0` (full AFT `+12 in`).
    pub fn cg_norm(&self) -> f32 {
        ((self.cg_offset_in + 12.0) / 24.0).clamp(0.0, 1.0)
    }

    /// Lateral fuel imbalance in kg (`> 0` right-heavy, `< 0` left-heavy).
    pub fn lateral_imbalance_kg(&self) -> f32 {
        self.fuel_right_kg - self.fuel_left_kg
    }
}

/// 1:1 X-Plane 10 start location mode in `Location -> Select Global Airport`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xp10StartLocation {
    RunwayThreshold,
    RampStart,
    FinalApproach3Nm,
    FinalApproach10Nm,
}

impl Xp10StartLocation {
    pub fn label(self) -> &'static str {
        match self {
            Self::RunwayThreshold => "Takeoff (Runway Threshold)",
            Self::RampStart => "Ramp Start / Gate (Cold & Dark)",
            Self::FinalApproach3Nm => "3 nm Final Approach (ILS)",
            Self::FinalApproach10Nm => "10 nm Final Approach (ILS)",
        }
    }

    /// Compute `(dx_m, alt_agl_m, dz_m)` relative to runway threshold on a 3° ILS glideslope.
    pub fn compute_final_spawn_offset_m(self, runway_hdg_deg: f32) -> (f32, f32, f32) {
        let dist_nm = match self {
            Self::FinalApproach3Nm => 3.0_f32,
            Self::FinalApproach10Nm => 10.0_f32,
            _ => return (0.0, 0.0, 0.0),
        };
        let dist_m = dist_nm * 1852.0;
        let alt_agl_m = dist_m * 3.0_f32.to_radians().tan();
        let back_rad = (runway_hdg_deg + 180.0).to_radians();
        let dx = back_rad.sin() * dist_m;
        let dz = -back_rad.cos() * dist_m;
        (dx, alt_agl_m, dz)
    }
}

#[derive(Debug, Clone)]
pub struct Xp10AirportEntry {
    pub icao: String,
    pub name: String,
    pub runways: Vec<String>,
    pub elevation_ft: f32,
}

/// 1:1 X-Plane 10 `Select Global Airport` search & runway/final picker state.
#[derive(Debug, Clone)]
pub struct Xp10GlobalAirportState {
    pub search_query: String,
    pub selected_airport_idx: usize,
    pub selected_runway_idx: usize,
    pub start_location: Xp10StartLocation,
    pub airports: Vec<Xp10AirportEntry>,
}

impl Default for Xp10GlobalAirportState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            selected_airport_idx: 0,
            selected_runway_idx: 0,
            start_location: Xp10StartLocation::FinalApproach3Nm,
            airports: vec![
                Xp10AirportEntry {
                    icao: "KSEA".into(),
                    name: "Seattle Tacoma Intl".into(),
                    runways: vec!["16L".into(), "16C".into(), "16R".into(), "34L".into(), "34C".into(), "34R".into()],
                    elevation_ft: 433.0,
                },
                Xp10AirportEntry {
                    icao: "KBFI".into(),
                    name: "Boeing Field / King County Intl".into(),
                    runways: vec!["14R".into(), "32L".into(), "14L".into(), "32R".into()],
                    elevation_ft: 21.0,
                },
                Xp10AirportEntry {
                    icao: "KPAE".into(),
                    name: "Snohomish County / Paine Field".into(),
                    runways: vec!["16R".into(), "34L".into(), "16L".into(), "34R".into()],
                    elevation_ft: 606.0,
                },
                Xp10AirportEntry {
                    icao: "KRNT".into(),
                    name: "Renton Municipal".into(),
                    runways: vec!["16".into(), "34".into()],
                    elevation_ft: 32.0,
                },
                Xp10AirportEntry {
                    icao: "KPDX".into(),
                    name: "Portland Intl".into(),
                    runways: vec!["10R".into(), "28L".into(), "10L".into(), "28R".into()],
                    elevation_ft: 31.0,
                },
                Xp10AirportEntry {
                    icao: "CYVR".into(),
                    name: "Vancouver Intl".into(),
                    runways: vec!["08L".into(), "26R".into(), "08R".into(), "26L".into()],
                    elevation_ft: 14.0,
                },
            ],
        }
    }
}

impl Xp10GlobalAirportState {
    pub fn filtered_indices(&self) -> Vec<usize> {
        let q = self.search_query.trim().to_ascii_lowercase();
        self.airports
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                q.is_empty()
                    || a.icao.to_ascii_lowercase().contains(&q)
                    || a.name.to_ascii_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// Classic X-Plane 10 5-tab `Joystick & Equipment` tab labels.
pub const XP10_JOYSTICK_TABS: [&str; 5] = [
    "Axis",
    "Buttons: Basic",
    "Buttons: Adv",
    "Keys",
    "Nullzone",
];

/// Evaluate authentic X-Plane 10 Joystick Nullzone + Non-Linear Control Response curve.
pub fn xp10_nullzone_curve(raw: f32, nullzone: f32, nonlinearity: f32) -> f32 {
    let nz = nullzone.clamp(0.0, 0.35);
    let nl = nonlinearity.clamp(0.0, 1.0);
    let a = raw.abs().clamp(0.0, 1.0);
    if a <= nz {
        return 0.0;
    }
    let norm = (a - nz) / (1.0 - nz).max(1e-4);
    let shaped = (1.0 - nl) * norm + nl * (norm * norm * norm);
    shaped.copysign(raw)
}

/// 1:1 X-Plane 10 `Environment -> Date & Time` dialog state (Month, Day, Local/GMT & Sun Phase).
#[derive(Debug, Clone)]
pub struct Xp10DateTimeState {
    pub month: u8,          // 1..=12
    pub day: u8,            // 1..=31
    pub local_hours: f32,   // 0.0..24.0
    pub gmt_offset_hrs: f32, // e.g. -8.0 for KSEA PST
    pub track_real_time: bool,
}

impl Default for Xp10DateTimeState {
    fn default() -> Self {
        Self {
            month: 7,
            day: 15,
            local_hours: 15.6,
            gmt_offset_hrs: -8.0,
            track_real_time: false,
        }
    }
}

impl Xp10DateTimeState {
    pub const MONTH_NAMES: [&'static str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];

    pub fn month_name(&self) -> &'static str {
        let idx = (self.month.clamp(1, 12) - 1) as usize;
        Self::MONTH_NAMES[idx]
    }

    pub fn utc_hours(&self) -> f32 {
        (self.local_hours - self.gmt_offset_hrs).rem_euclid(24.0)
    }

    pub fn format_hhmm(hours: f32) -> String {
        let h_norm = hours.rem_euclid(24.0);
        let hh = h_norm.floor() as u32 % 24;
        let mm = ((h_norm - h_norm.floor()) * 60.0).round() as u32 % 60;
        format!("{hh:02}:{mm:02}")
    }

    pub fn formatted_local(&self) -> String {
        Self::format_hhmm(self.local_hours)
    }

    pub fn formatted_utc(&self) -> String {
        format!("{}Z", Self::format_hhmm(self.utc_hours()))
    }

    pub fn sun_phase_label(&self) -> &'static str {
        let h = self.local_hours.rem_euclid(24.0);
        if (5.5..7.5).contains(&h) {
            "Dawn / Sunrise"
        } else if (7.5..17.2).contains(&h) {
            "Daylight"
        } else if (17.2..19.5).contains(&h) {
            "Golden Hour / Sunset"
        } else if (19.5..21.0).contains(&h) {
            "Twilight / Dusk"
        } else {
            "Night (LIT Active)"
        }
    }
}

/// 1:1 X-Plane 10 `Settings -> Sound` 5-channel audio mixer & ATC speech settings.
#[derive(Debug, Clone)]
pub struct Xp10SoundSettings {
    pub enabled: bool,
    pub master: f32,
    pub engine_prop: f32,
    pub avionics_interior: f32,
    pub weather_wind: f32,
    pub atc_radios: f32,
    pub verbal_atc: bool,
    pub text_atc: bool,
}

impl Default for Xp10SoundSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            master: 0.85,
            engine_prop: 0.90,
            avionics_interior: 0.75,
            weather_wind: 0.65,
            atc_radios: 0.80,
            verbal_atc: true,
            text_atc: true,
        }
    }
}

impl Xp10SoundSettings {
    pub fn effective_gain(&self, channel: f32) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        (self.master.clamp(0.0, 1.0) * channel.clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

/// All 9 iconic X-Plane 10 `Aircraft -> Aircraft & Situations -> Special Starts` scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xp10SpecialStart {
    CarrierCatapult,
    CarrierApproach,
    FrigateApproach,
    OilRigApproach,
    GliderWinch,
    GliderTow,
    AirDrop,
    ShuttleFinal,
    ForestFire,
}

impl Xp10SpecialStart {
    pub const ALL: [Self; 9] = [
        Self::CarrierCatapult,
        Self::CarrierApproach,
        Self::FrigateApproach,
        Self::OilRigApproach,
        Self::GliderWinch,
        Self::GliderTow,
        Self::AirDrop,
        Self::ShuttleFinal,
        Self::ForestFire,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CarrierCatapult => "Carrier Catapult Shot (USS Nimitz)",
            Self::CarrierApproach => "Carrier Final Approach (3 nm ILS)",
            Self::FrigateApproach => "Frigate Helipad Approach (USS Perry)",
            Self::OilRigApproach => "Oil Rig Helipad Approach (Puget Sound)",
            Self::GliderWinch => "Glider Winch Launch (300m AGL)",
            Self::GliderTow => "Glider Aero-Tow Launch (Behind Towplane)",
            Self::AirDrop => "B-52 / SCA Air-Drop Release (35,000 ft)",
            Self::ShuttleFinal => "Space Shuttle Final Approach (20° Glideslope)",
            Self::ForestFire => "Forest Fire Water-Bomber Run (CL-415)",
        }
    }

    pub fn initial_altitude_ft(self) -> f32 {
        match self {
            Self::CarrierCatapult => 65.0,
            Self::CarrierApproach => 1020.0,
            Self::FrigateApproach => 320.0,
            Self::OilRigApproach => 240.0,
            Self::GliderWinch => 984.0,
            Self::GliderTow => 1500.0,
            Self::AirDrop => 35_000.0,
            Self::ShuttleFinal => 12_000.0,
            Self::ForestFire => 1800.0,
        }
    }

    pub fn initial_ias_kts(self) -> f32 {
        match self {
            Self::CarrierCatapult => 0.0,
            Self::CarrierApproach => 138.0,
            Self::FrigateApproach => 52.0,
            Self::OilRigApproach => 45.0,
            Self::GliderWinch => 66.0,
            Self::GliderTow => 68.0,
            Self::AirDrop => 260.0,
            Self::ShuttleFinal => 295.0,
            Self::ForestFire => 115.0,
        }
    }
}

/// 1:1 X-Plane 10 `Aircraft -> Aircraft & Situations` state (Special Starts, Other Aircraft AI, Saved Situations).
#[derive(Debug, Clone)]
pub struct Xp10SituationsState {
    pub active_tab: usize, // 0=Special Starts, 1=Other Aircraft, 2=Saved Situations
    pub selected_start: Xp10SpecialStart,
    pub ai_aircraft_count: usize,
    pub ai_fleet_names: Vec<String>,
}

impl Default for Xp10SituationsState {
    fn default() -> Self {
        Self {
            active_tab: 0,
            selected_start: Xp10SpecialStart::CarrierCatapult,
            ai_aircraft_count: 4,
            ai_fleet_names: vec![
                "Boeing 747-400 United".into(),
                "Beechcraft Baron B58".into(),
                "King Air C90B".into(),
                "F-4 Phantom II".into(),
                "Cessna 172SP Skyhawk".into(),
                "Bell 206B JetRanger".into(),
            ],
        }
    }
}

impl Xp10SituationsState {
    pub const TAB_NAMES: [&'static str; 3] = [
        "Special Starts",
        "Other Aircraft",
        "Saved Situations",
    ];

    pub fn set_ai_count(&mut self, n: usize) {
        self.ai_aircraft_count = n.min(10);
    }
}

/// 1:1 Classic X-Plane 10 `Settings -> Rendering Options` state wired live to `SceneRenderer`.
#[derive(Debug, Clone)]
pub struct Xp10RenderingOptions {
    pub texture_res: usize,       // 0..=4: Very Low, Normal, High, Very High, Extreme
    pub trees: usize,             // 0..=4: None, Sparse, Populated, Filled In, Overgrown
    pub objects: usize,           // 0..=4: None, Default, A Lot, Tons, Extreme
    pub roads: usize,             // 0..=4: None, Default, Tons, Extreme, Insane
    pub cars: usize,              // 0..=3: None, Kansas Residential, Chicago Suburbs, Siberian Winter
    pub world_detail: usize,      // 0..=4: Very Low, Low, Medium, High, Very High
    pub shadow_detail: usize,     // 0..=4: Static, Overlay, 3D on Aircraft, Global Low, Global Melt
    pub water_reflection: usize,  // 0..=4: None, Low, Medium, High, Complete
    pub hdr_rendering: bool,
    pub atmospheric_scattering: bool,
    pub volumetric_fog: bool,
    pub runways_follow_contours: bool,
    pub lateral_fov_deg: f32,
}

impl Default for Xp10RenderingOptions {
    fn default() -> Self {
        Self {
            texture_res: 3, // Very High
            trees: 3,       // Filled In
            objects: 3,     // Tons
            roads: 2,       // Tons
            cars: 2,        // Chicago Suburbs
            world_detail: 3,// High
            shadow_detail: 3,// Global Low
            water_reflection: 3,// High
            hdr_rendering: true,
            atmospheric_scattering: true,
            volumetric_fog: true,
            runways_follow_contours: true,
            lateral_fov_deg: 62.0,
        }
    }
}

impl Xp10RenderingOptions {
    pub const TEX_LABELS: [&'static str; 5] = ["Very Low", "Normal", "High", "Very High", "Extreme"];
    pub const TREE_LABELS: [&'static str; 5] = ["None", "Sparse", "Populated", "Filled In", "Overgrown"];
    pub const OBJ_LABELS: [&'static str; 5] = ["None", "Default", "A Lot", "Tons", "Extreme"];
    pub const ROAD_LABELS: [&'static str; 5] = ["None", "Default", "Tons", "Extreme", "Insane"];
    pub const CAR_LABELS: [&'static str; 4] = ["None", "Kansas Residential", "Chicago Suburbs", "Siberian Winter"];
    pub const DETAIL_LABELS: [&'static str; 5] = ["Very Low", "Low", "Medium", "High", "Very High"];
    pub const SHADOW_LABELS: [&'static str; 5] = ["Static", "Overlay", "3D on Aircraft", "Global Low", "Global Melt"];
    pub const WATER_LABELS: [&'static str; 5] = ["None", "Low", "Medium", "High", "Complete"];

    /// Estimated GPU VRAM footprint in megabytes (authentic X-Plane 10 bottom readout).
    pub fn estimated_vram_mb(&self) -> u32 {
        let tex_mb = [160u32, 340, 620, 1080, 1840][self.texture_res.min(4)];
        let obj_mb = (self.objects.min(4) as u32) * 145 + (self.trees.min(4) as u32) * 70;
        let fx_mb = if self.hdr_rendering { 280 } else { 80 }
            + (self.shadow_detail.min(4) as u32) * 65
            + (self.water_reflection.min(4) as u32) * 55;
        tex_mb + obj_mb + fx_mb
    }

    /// World visibility / draw distance in meters mapped from `world_detail` & `volumetric_fog`.
    pub fn visibility_distance_m(&self) -> f32 {
        let base = [12_000.0_f32, 20_000.0, 28_000.0, 38_000.0, 52_000.0][self.world_detail.min(4)];
        if self.volumetric_fog { base } else { base * 1.25 }
    }

    pub fn clamped_fov_deg(&self) -> f32 {
        self.lateral_fov_deg.clamp(45.0, 100.0)
    }
}

/// Authentic 1:1 X-Plane 10 4-mode `Location -> Local Map` chart style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Xp10LocalMapMode {
    Textured,
    Sectional,
    LowEnroute,
    HighEnroute,
}

impl Xp10LocalMapMode {
    pub const ALL: [Self; 4] = [
        Self::Textured,
        Self::Sectional,
        Self::LowEnroute,
        Self::HighEnroute,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Textured => "Textured",
            Self::Sectional => "Sectional",
            Self::LowEnroute => "Low Enroute",
            Self::HighEnroute => "High Enroute",
        }
    }

    /// Chart background RGB tint matching authentic X-Plane 10 map modes.
    pub fn bg_rgb(self) -> [u8; 3] {
        match self {
            Self::Textured => [14, 24, 34],
            Self::Sectional => [216, 224, 206],
            Self::LowEnroute => [226, 232, 238],
            Self::HighEnroute => [16, 22, 34],
        }
    }

    pub fn is_light_chart(self) -> bool {
        matches!(self, Self::Sectional | Self::LowEnroute)
    }
}

/// Convert a click/drag point on the 1:1 X-Plane 10 Local Map canvas into world `(x, z)` meters.
pub fn local_map_screen_to_world_m(
    click_x: f32,
    click_y: f32,
    center_x: f32,
    center_y: f32,
    ac_x: f32,
    ac_z: f32,
    px_per_m: f32,
) -> (f32, f32) {
    let scale = px_per_m.max(1e-6);
    (
        ac_x + (click_x - center_x) / scale,
        ac_z + (click_y - center_y) / scale,
    )
}

/// Execute an authentic X-Plane 10 3D cockpit Garmin GNS 430/530 or Radio Stack manipulator command
/// (e.g. `sim/GPS/g430n1_com_ff`, `sim/GPS/g430n1_nav_ff`, `sim/GPS/g430n1_cdi`, `sim/GPS/g430n1_zoom_in`,
/// `sim/GPS/g430n1_page_up`, `sim/GPS/g430n1_fpl`, `sim/radios/stby_com1_coarse_up`, etc.).
/// Returns `true` if the command was handled.
#[allow(clippy::too_many_arguments)]
pub fn execute_xp10_garmin_command(
    cmd: &str,
    com_act_10khz: &mut i32,
    com_stby_10khz: &mut i32,
    nav_act_10khz: &mut i32,
    nav_stby_10khz: &mut i32,
    cdi_gps: &mut bool,
    page: &mut u8,
    range_nm: &mut f32,
) -> bool {
    match cmd {
        "sim/GPS/g430n1_com_ff" | "sim/radios/com1_standy_flip" => {
            std::mem::swap(com_act_10khz, com_stby_10khz);
            true
        }
        "sim/GPS/g430n1_nav_ff" | "sim/radios/nav1_standy_flip" => {
            std::mem::swap(nav_act_10khz, nav_stby_10khz);
            true
        }
        "sim/GPS/g430n1_cdi" => {
            *cdi_gps = !*cdi_gps;
            true
        }
        "sim/GPS/g430n1_zoom_in" => {
            *range_nm = (*range_nm * 0.5).clamp(2.0, 40.0);
            true
        }
        "sim/GPS/g430n1_zoom_out" => {
            *range_nm = (*range_nm * 2.0).clamp(2.0, 40.0);
            true
        }
        "sim/GPS/g430n1_page_up" | "sim/GPS/g430n1_chapter_up" => {
            *page = (*page + 1) % 4;
            true
        }
        "sim/GPS/g430n1_page_dn" | "sim/GPS/g430n1_chapter_dn" => {
            *page = (*page + 3) % 4;
            true
        }
        "sim/GPS/g430n1_fpl" => {
            *page = 2;
            true
        }
        "sim/GPS/g430n1_direct" | "sim/GPS/g430n1_clr" => {
            *page = 0;
            true
        }
        "sim/GPS/g430n1_proc" | "sim/GPS/g430n1_msg" => {
            *page = 3;
            true
        }
        "sim/radios/stby_com1_coarse_up" => {
            *com_stby_10khz = (*com_stby_10khz + 100).clamp(11800, 13697);
            true
        }
        "sim/radios/stby_com1_coarse_down" => {
            *com_stby_10khz = (*com_stby_10khz - 100).clamp(11800, 13697);
            true
        }
        "sim/radios/stby_com1_fine_up" => {
            *com_stby_10khz = (*com_stby_10khz + 5).clamp(11800, 13697);
            true
        }
        "sim/radios/stby_com1_fine_down" => {
            *com_stby_10khz = (*com_stby_10khz - 5).clamp(11800, 13697);
            true
        }
        "sim/radios/stby_nav1_coarse_up" => {
            *nav_stby_10khz = (*nav_stby_10khz + 100).clamp(10800, 11795);
            true
        }
        "sim/radios/stby_nav1_coarse_down" => {
            *nav_stby_10khz = (*nav_stby_10khz - 100).clamp(10800, 11795);
            true
        }
        "sim/radios/stby_nav1_fine_up" => {
            *nav_stby_10khz = (*nav_stby_10khz + 5).clamp(10800, 11795);
            true
        }
        "sim/radios/stby_nav1_fine_down" => {
            *nav_stby_10khz = (*nav_stby_10khz - 5).clamp(10800, 11795);
            true
        }
        _ => false,
    }
}

/// Unified 1:1 X-Plane 10 3D Cockpit Autopilot & Transponder (`XPDR`) state.
#[derive(Debug, Clone)]
pub struct Xp10AutopilotXpdrState {
    pub servos_on: bool,
    pub fd_on: bool,
    pub hdg_mode: bool,
    pub nav_mode: bool,
    pub alt_mode: bool,
    pub apr_mode: bool,
    pub vs_mode: bool,
    pub squawk_code: u16,
    pub xpdr_mode: u8, // 0=OFF, 1=STBY, 2=ON, 3=ALT
    pub xpdr_ident: bool,
}

impl Default for Xp10AutopilotXpdrState {
    fn default() -> Self {
        Self {
            servos_on: true,
            fd_on: true,
            hdg_mode: true,
            nav_mode: false,
            alt_mode: true,
            apr_mode: false,
            vs_mode: false,
            squawk_code: 1200,
            xpdr_mode: 3, // ALT
            xpdr_ident: false,
        }
    }
}

/// Execute an authentic X-Plane 10 3D cockpit Autopilot (`sim/autopilot/*`) or Transponder (`sim/transponder/*`) command.
pub fn execute_xp10_autopilot_xpdr_command(cmd: &str, st: &mut Xp10AutopilotXpdrState) -> bool {
    let step_octal_digit = |code: u16, place: u16, delta: i32| -> u16 {
        let d = ((code / place) % 10) as i32;
        let nd = (d + delta).rem_euclid(8) as u16;
        code - (d as u16) * place + nd * place
    };
    match cmd {
        "sim/autopilot/servos_toggle" | "sim/autopilot/servos_on" => {
            st.servos_on = !st.servos_on;
            true
        }
        "sim/autopilot/flight_director_toggle" | "sim/autopilot/fdir_toggle" => {
            st.fd_on = !st.fd_on;
            true
        }
        "sim/autopilot/heading" => {
            st.hdg_mode = !st.hdg_mode;
            if st.hdg_mode {
                st.nav_mode = false;
            }
            true
        }
        "sim/autopilot/NAV" => {
            st.nav_mode = !st.nav_mode;
            if st.nav_mode {
                st.hdg_mode = false;
            }
            true
        }
        "sim/autopilot/altitude_hold" => {
            st.alt_mode = !st.alt_mode;
            if st.alt_mode {
                st.vs_mode = false;
            }
            true
        }
        "sim/autopilot/vertical_speed" => {
            st.vs_mode = !st.vs_mode;
            if st.vs_mode {
                st.alt_mode = false;
            }
            true
        }
        "sim/autopilot/approach" => {
            st.apr_mode = !st.apr_mode;
            true
        }
        "sim/transponder/transponder_ident" => {
            st.xpdr_ident = !st.xpdr_ident;
            true
        }
        "sim/transponder/transponder_mode_up" => {
            st.xpdr_mode = (st.xpdr_mode + 1).min(3);
            true
        }
        "sim/transponder/transponder_mode_dn" => {
            st.xpdr_mode = st.xpdr_mode.saturating_sub(1);
            true
        }
        "sim/transponder/transponder_thousands_up" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 1000, 1);
            true
        }
        "sim/transponder/transponder_thousands_down" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 1000, -1);
            true
        }
        "sim/transponder/transponder_hundreds_up" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 100, 1);
            true
        }
        "sim/transponder/transponder_hundreds_down" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 100, -1);
            true
        }
        "sim/transponder/transponder_tens_up" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 10, 1);
            true
        }
        "sim/transponder/transponder_tens_down" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 10, -1);
            true
        }
        "sim/transponder/transponder_ones_up" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 1, 1);
            true
        }
        "sim/transponder/transponder_ones_down" => {
            st.squawk_code = step_octal_digit(st.squawk_code, 1, -1);
            true
        }
        _ => false,
    }
}

/// Universal X-Plane 10 3D cockpit electrical, lighting, fuel, anti-ice & instrument switch state
/// (works identically on ANY stock or third-party X-Plane 10 `.acf`/`.obj` aircraft).
#[derive(Debug, Clone)]
pub struct Xp10SystemsSwitches {
    pub battery_on: bool,
    pub avionics_on: bool,
    pub beacon: bool,
    pub landing: bool,
    pub taxi: bool,
    pub nav: bool,
    pub strobe: bool,
    pub fuel_pump: bool,
    pub pitot_heat: bool,
    pub baro_inhg: f32,
}

impl Default for Xp10SystemsSwitches {
    fn default() -> Self {
        Self {
            battery_on: true,
            avionics_on: true,
            beacon: true,
            landing: false,
            taxi: false,
            nav: true,
            strobe: true,
            fuel_pump: false,
            pitot_heat: false,
            baro_inhg: 29.92,
        }
    }
}

/// Execute any standard X-Plane 10 electrical, lighting, fuel, anti-ice, or barometer 3D cockpit command.
pub fn execute_xp10_universal_command(cmd: &str, sw: &mut Xp10SystemsSwitches) -> bool {
    match cmd {
        "sim/electrical/battery_1_toggle" | "sim/electrical/batteries_toggle" => {
            sw.battery_on = !sw.battery_on;
            true
        }
        "sim/electrical/battery_1_on" => {
            sw.battery_on = true;
            true
        }
        "sim/electrical/battery_1_off" => {
            sw.battery_on = false;
            true
        }
        "sim/systems/avionics_toggle" => {
            sw.avionics_on = !sw.avionics_on;
            true
        }
        "sim/systems/avionics_on" => {
            sw.avionics_on = true;
            true
        }
        "sim/systems/avionics_off" => {
            sw.avionics_on = false;
            true
        }
        "sim/lights/beacon_lights_toggle" => {
            sw.beacon = !sw.beacon;
            true
        }
        "sim/lights/landing_lights_toggle" => {
            sw.landing = !sw.landing;
            true
        }
        "sim/lights/taxi_lights_toggle" => {
            sw.taxi = !sw.taxi;
            true
        }
        "sim/lights/nav_lights_toggle" => {
            sw.nav = !sw.nav;
            true
        }
        "sim/lights/strobe_lights_toggle" => {
            sw.strobe = !sw.strobe;
            true
        }
        "sim/fuel/fuel_pumps_tog" | "sim/fuel/fuel_pump_1_tog" => {
            sw.fuel_pump = !sw.fuel_pump;
            true
        }
        "sim/ice/pitot_heat0_tog" | "sim/ice/pitot_heat_tog" => {
            sw.pitot_heat = !sw.pitot_heat;
            true
        }
        "sim/instruments/barometer_up" => {
            sw.baro_inhg = (sw.baro_inhg + 0.01).clamp(28.00, 31.00);
            true
        }
        "sim/instruments/barometer_down" => {
            sw.baro_inhg = (sw.baro_inhg - 0.01).clamp(28.00, 31.00);
            true
        }
        "sim/instruments/barometer_2992" => {
            sw.baro_inhg = 29.92;
            true
        }
        _ => false,
    }
}

/// Format the classic X-Plane 10/11 top-left monospace `Data Output` telemetry block (1:1 columns).
#[allow(clippy::too_many_arguments)]
pub fn format_xp10_data_output(
    fps: f32,
    ias_kts: f32,
    tas_kts: f32,
    mach: f32,
    g_load: f32,
    pitch_deg: f32,
    roll_deg: f32,
    hdg_deg: f32,
    lat_deg: f64,
    lon_deg: f64,
    alt_msl_ft: f32,
    alt_agl_ft: f32,
    n1_pct: f32,
) -> Vec<String> {
    vec![
        format!("f-act  {:6.2} /sec | f-sim  {:6.2} /sec | frame {:6.4} time", fps, fps.max(19.9), 1.0 / fps.max(1.0)),
        format!("Vind   {:6.1} kias | Vtrue  {:6.1} ktas | Mach  {:6.3}      ", ias_kts, tas_kts, mach),
        format!("Gload  {:6.2} norm | pitch  {:6.2} deg  | roll  {:6.2} deg ", g_load, pitch_deg, roll_deg),
        format!("hding  {:6.1} mag  | lat   {:8.4} deg | lon  {:9.4} deg", hdg_deg, lat_deg, lon_deg),
        format!("altmsl {:6.0} ft   | altagl {:6.0} ft   | N1    {:6.1} %   ", alt_msl_ft, alt_agl_ft, n1_pct),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn situation_snapshot_save_load_roundtrip() {
        let tmp = std::env::temp_dir().join("openxplane_test_v1.sit");
        let sit = FlightSituation {
            airport_icao: "KSEA".to_string(),
            pos_xyz: [120.5, 450.0, -1800.0],
            quat_xyzw: [0.02, 0.15, -0.05, 0.987],
            vel_xyz: [12.0, -4.5, -68.0],
            fuel_kg: 1240.5,
            time_of_day_hours: 19.25,
            wind_speed_mps: 8.5,
            wind_from_deg: 240.0,
            gear_down: true,
            flaps: 0.65,
        };
        sit.save(&tmp).expect("save .sit");
        let loaded = FlightSituation::load(&tmp).expect("load .sit");
        assert_eq!(loaded.airport_icao, "KSEA");
        assert!((loaded.pos_xyz[1] - 450.0).abs() < 1e-2);
        assert!((loaded.vel_xyz[2] + 68.0).abs() < 1e-2);
        assert!((loaded.flaps - 0.65).abs() < 1e-2);
        assert!(loaded.gear_down);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn logbook_and_fdr_export_roundtrip() {
        let tmp_prof = std::env::temp_dir().join("openxplane_logbook_test.toml");
        let mut p = UserProfile::default();
        p.logbook.total_flight_sec = 420.5;
        p.logbook.total_landings = 7;
        p.logbook.max_mach = 1.42;
        p.logbook.max_altitude_ft = 172_000.0;
        p.logbook.aircraft_flown = 5;
        p.save(&tmp_prof).expect("save logbook");
        let loaded = UserProfile::load_or_default(&tmp_prof);
        assert_eq!(loaded.logbook.total_landings, 7);
        assert!((loaded.logbook.max_mach - 1.42).abs() < 0.01);
        assert_eq!(loaded.logbook.aircraft_flown, 5);
        let _ = fs::remove_file(&tmp_prof);

        let tmp_fdr = std::env::temp_dir().join("openxplane_test.fdr");
        let samples = vec![
            FdrSample {
                time_sec: 0.0,
                alt_ft_msl: 433.0,
                ias_kts: 0.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
                heading_deg: 160.0,
                vsi_fpm: 0.0,
            },
            FdrSample {
                time_sec: 1.0,
                alt_ft_msl: 450.0,
                ias_kts: 65.0,
                pitch_deg: 8.5,
                roll_deg: 1.2,
                heading_deg: 160.0,
                vsi_fpm: 650.0,
            },
        ];
        export_fdr_file(&tmp_fdr, "Cessna_172SP.acf", &samples).expect("export fdr");
        let text = fs::read_to_string(&tmp_fdr).expect("read fdr");
        assert!(text.starts_with("A\n2\nACFT,Cessna_172SP.acf\n"));
        assert!(text.contains("DATA,1.00,450.0,65.0,8.50,1.20,160.0,650"));
        let _ = fs::remove_file(&tmp_fdr);
    }

    #[test]
    fn profile_roundtrip_and_real_scenery_packs() {
        let tmp = std::env::temp_dir().join("openxplane_test_profile.toml");
        let mut p = UserProfile::default();
        p.callsign = "OXPL1".to_string();
        p.last_airport = "KJFK".to_string();
        p.mp_enabled = true;
        p.save(&tmp).expect("save profile");
        let loaded = UserProfile::load_or_default(&tmp);
        assert_eq!(loaded.callsign, "OXPL1");
        assert_eq!(loaded.last_airport, "KJFK");
        assert!(loaded.mp_enabled);
        let _ = fs::remove_file(&tmp);

        let xp_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        if xp_root.join("Custom Scenery/scenery_packs.ini").is_file() {
            let packs = load_scenery_packs(&xp_root);
            assert!(!packs.is_empty(), "expected scenery_packs.ini entries");
        }
        let c172 = xp_root.join("Aircraft/General Aviation/Cessna 172SP");
        if c172.is_dir() {
            let livs = discover_liveries(&c172);
            assert!(livs.len() >= 2, "expected liveries for Cessna 172SP, got {:?}", livs);
        }
    }

    #[test]
    fn joystick_curve_and_profile_roundtrip() {
        let cfg = JoystickConfig {
            enabled: true,
            deadzone: 0.08,
            response_curve: 0.5,
            invert_pitch: true,
            invert_throttle: false,
        };
        assert_eq!(cfg.apply_axis(0.05), 0.0, "inside deadzone must be 0");
        assert!(
            cfg.apply_axis(0.5) < 0.5 && cfg.apply_axis(0.5) > 0.2,
            "exponential curve should soften mid-stick response"
        );
        assert!((cfg.apply_axis(-1.0) + 1.0).abs() < 1e-4);

        let tmp = std::env::temp_dir().join("openxplane_test_joystick_profile.toml");
        let mut p = UserProfile::default();
        p.joystick = cfg;
        p.save(&tmp).expect("save joystick profile");
        let loaded = UserProfile::load_or_default(&tmp);
        assert!((loaded.joystick.deadzone - 0.08).abs() < 1e-3);
        assert!((loaded.joystick.response_curve - 0.5).abs() < 1e-3);
        assert!(loaded.joystick.invert_pitch);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn quick_look_and_scenery_packs_roundtrip() {
        let tmp = std::env::temp_dir().join("openxplane_test_ql_profile.toml");
        let mut p = UserProfile::default();
        p.quick_looks[3] = [0.12, 0.05, -0.22, -45.0, -12.0];
        p.vatsim_cid = "1423567".to_string();
        p.auto_hide_menubar = false;
        p.save(&tmp).expect("save profile");
        let loaded = UserProfile::load_or_default(&tmp);
        assert!((loaded.quick_looks[3][0] - 0.12).abs() < 1e-2);
        assert!((loaded.quick_looks[3][3] + 45.0).abs() < 0.2);
        assert_eq!(loaded.vatsim_cid, "1423567");
        assert!(!loaded.auto_hide_menubar);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn xp10_data_output_formatting_1to1() {
        let rows = format_xp10_data_output(60.0, 248.5, 272.0, 0.42, 1.02, 4.5, -1.2, 162.0, 47.449, -122.309, 5400.0, 4967.0, 88.4);
        assert_eq!(rows.len(), 5);
        assert!(rows[0].contains("f-act") && rows[1].contains("kias") && rows[4].contains("altmsl"));
    }

    #[test]
    fn xp11_ui_palette_linear_contrast_check() {
        // Verify WCAG-compliant contrast ratio between XP11 dark-slate panel (#0F1724) and light UI text (#E8F0F8)
        let bg = (15.0f32 / 255.0).powf(2.2) * 0.2126
            + (23.0f32 / 255.0).powf(2.2) * 0.7152
            + (36.0f32 / 255.0).powf(2.2) * 0.0722;
        let fg = (232.0f32 / 255.0).powf(2.2) * 0.2126
            + (240.0f32 / 255.0).powf(2.2) * 0.7152
            + (248.0f32 / 255.0).powf(2.2) * 0.0722;
        let ratio = (fg + 0.05) / (bg + 0.05);
        assert!(ratio > 12.0, "XP11 UI palette contrast ratio must exceed 12:1 (got {ratio:.2})");
    }

    #[test]
    fn discover_real_xplane_aircraft_icons() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        let b738 = xp.join("Aircraft/Heavy Metal/B737-800X/b738.acf");
        if b738.is_file() {
            let icon = discover_aircraft_icon(&b738);
            assert!(icon.is_some(), "Expected b738_icon11.png for Zibo 737-800X");
        }
        let b747 = xp.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if b747.is_file() {
            let icon = discover_aircraft_icon(&b747);
            assert!(icon.is_some(), "Expected 747-400 United_icon.png for B747-400");
        }
    }

    #[test]
    fn replay_scrubber_timecode_formatting() {
        assert_eq!(format_replay_timecode(0.0), "00:00.0");
        assert_eq!(format_replay_timecode(42.4), "00:42.4");
        assert_eq!(format_replay_timecode(125.5), "02:05.5");
    }

    #[test]
    fn joystick_response_curve_monotonic_and_symmetric() {
        let cfg = JoystickConfig {
            deadzone: 0.08,
            response_curve: 0.5,
            invert_pitch: false,
            ..Default::default()
        };
        let pts = sample_joystick_curve(&cfg, 40);
        assert_eq!(pts.len(), 41);
        assert!((pts[0].1 + 1.0).abs() < 1e-3 && (pts[40].1 - 1.0).abs() < 1e-3);
        assert!(pts[20].1.abs() < 1e-5, "Center deadzone must output 0");
        for w in pts.windows(2) {
            assert!(w[1].1 >= w[0].1 - 1e-5, "Joystick curve must be monotonically non-decreasing");
        }
    }

    #[test]
    fn weather_atmosphere_isa_and_qnh_conversion() {
        assert!((isa_temp_c_at_alt_ft(0.0, 15.0) - 15.0).abs() < 0.01);
        assert!((isa_temp_c_at_alt_ft(10_000.0, 15.0) - (-4.8)).abs() < 0.1);
        assert!((qnh_inhg_to_hpa(29.92) - 1013.2).abs() < 0.2);
    }

    #[test]
    fn airfoil_polar_cl_stall_and_drag_bucket() {
        let pts = sample_naca2412_polar(60);
        assert_eq!(pts.len(), 61);
        let peak_cl = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        let min_cd = pts.iter().map(|p| p.2).fold(f32::INFINITY, f32::min);
        assert!(peak_cl > 1.4 && peak_cl < 1.75, "NACA 2412 peak Cl ~1.6 (got {peak_cl})");
        assert!(min_cd < 0.012, "NACA 2412 minimum drag bucket < 0.012 (got {min_cd})");
    }

    #[test]
    fn ils_localizer_feather_geometry_valid() {
        let tri = compute_ils_feather_polygon(0.0, 0.0, 0.0, 10_000.0, 3.0);
        assert_eq!(tri[0], (0.0, 0.0));
        // Back-course of heading 0 (North / -Z) extends South (+Z)
        assert!(tri[1].1 > 9_900.0 && tri[2].1 > 9_900.0);
        // Symmetric lateral spread around X = 0
        assert!((tri[1].0 + tri[2].0).abs() < 1e-2);
        assert!((tri[2].0 - tri[1].0).abs() > 1_000.0);
    }

    #[test]
    fn gns530_frequency_swap_and_ete_math() {
        let mut gns = Gns530State::default();
        assert!((gns.com_active_mhz - 119.90).abs() < 1e-3);
        gns.swap_com();
        assert!((gns.com_active_mhz - 121.70).abs() < 1e-3);
        gns.swap_vloc();
        assert!((gns.vloc_active_mhz - 116.80).abs() < 1e-3);
        gns.toggle_cdi();
        assert!(!gns.cdi_gps);
        assert_eq!(format_ete_mmss(10.0, 120.0), "05:00");
        assert_eq!(format_ete_mmss(5.0, 0.0), "--:--");
    }

    #[test]
    fn fmc_cdu_page_switching_and_scratchpad() {
        let mut cdu = FmcCduState::default();
        assert_eq!(cdu.page, FmcCduPage::Legs);
        cdu.set_page(FmcCduPage::InitRef);
        assert_eq!(cdu.page, FmcCduPage::InitRef);
        cdu.push_scratch("FL360");
        assert_eq!(cdu.scratchpad, "FL360");
        assert!(cdu.exec_lit);
        cdu.press_exec();
        assert!(!cdu.exec_lit);
        assert!(cdu.scratchpad.is_empty());
    }

    #[test]
    fn g1000_pfd_heading_wrap_and_alt_capture() {
        let mut pfd = G1000PfdState::default();
        pfd.step_heading(180.0);
        assert!((pfd.selected_hdg_deg - 30.0).abs() < 1e-3);
        pfd.step_heading(-45.0);
        assert!((pfd.selected_hdg_deg - 345.0).abs() < 1e-3);
        pfd.step_altitude(500.0);
        assert!((pfd.selected_alt_ft - 4000.0).abs() < 1e-3);
        assert!(pfd.altitude_capture_armed(3850.0));
        assert!(!pfd.altitude_capture_armed(3000.0));
    }

    #[test]
    fn xp11_settings_7_tabs_and_data_output_rows() {
        assert_eq!(Xp11SettingsTab::ALL.len(), 7);
        assert_eq!(Xp11SettingsTab::DataOutput.label(), "Data Output");
        let st = Xp11SettingsState::default();
        assert_eq!(st.data_output_rows.len(), 10);
        assert!(st.data_output_rows.iter().filter(|r| r.show_in_cockpit).count() >= 5);
    }

    #[test]
    fn xp11_live_ias_and_main_menu_state() {
        assert!((live_ias_knots(142.0, 10.0) - 142.0).abs() < 1e-3);
        assert!((live_ias_knots(0.0, 100.0) - 194.3844).abs() < 0.05);
        assert!((live_ias_knots(0.0, 0.0)).abs() < 1e-3);
    }

    #[test]
    fn xp10_qflite_uv_tiles_valid_and_non_overlapping() {
        let (a0, a1) = qflite_tile_uv(0, 0);
        let (b0, b1) = qflite_tile_uv(0, 1);
        let (c0, c1) = qflite_tile_uv(2, 3);
        assert!(a0[0] >= 0.0 && a1[0] < b0[0]);
        assert!(b1[0] < 0.5 && c1[0] <= 0.80);
        assert!(a0[1] > 0.10 && c1[1] <= 1.0);
        assert!(a1[1] < c0[1]);
    }

    #[test]
    fn xp10_classic_palette_and_quickflight_state() {
        let mut qf = Xp10QuickFlightState::default();
        assert_eq!(qf.weather_label(), "Scattered");
        assert!((qf.time_of_day_hours() - 17.5).abs() < 1e-3);
        qf.time_col = 3;
        assert_eq!(qf.time_label(), "Night (22:00)");
        assert!(XP10_GREEN_BTN[1] > XP10_GREEN_BTN[0] && XP10_GREEN_BTN[1] > XP10_GREEN_BTN[2]);
    }

    #[test]
    fn xp10_garmin_430_cockpit_commands_1to1() {
        let (mut ca, mut cs, mut na, mut ns) = (11990, 12170, 11030, 11680);
        let (mut gps, mut page, mut rng) = (true, 0u8, 10.0f32);
        assert!(execute_xp10_garmin_command("sim/GPS/g430n1_com_ff", &mut ca, &mut cs, &mut na, &mut ns, &mut gps, &mut page, &mut rng));
        assert_eq!(ca, 12170);
        assert!(execute_xp10_garmin_command("sim/GPS/g430n1_nav_ff", &mut ca, &mut cs, &mut na, &mut ns, &mut gps, &mut page, &mut rng));
        assert_eq!(na, 11680);
        assert!(execute_xp10_garmin_command("sim/GPS/g430n1_cdi", &mut ca, &mut cs, &mut na, &mut ns, &mut gps, &mut page, &mut rng));
        assert!(!gps);
        assert!(execute_xp10_garmin_command("sim/GPS/g430n1_page_up", &mut ca, &mut cs, &mut na, &mut ns, &mut gps, &mut page, &mut rng));
        assert_eq!(page, 1);
        assert!(execute_xp10_garmin_command("sim/GPS/g430n1_zoom_in", &mut ca, &mut cs, &mut na, &mut ns, &mut gps, &mut page, &mut rng));
        assert!((rng - 5.0).abs() < 1e-3);
        assert!(execute_xp10_garmin_command("sim/GPS/g430n1_fpl", &mut ca, &mut cs, &mut na, &mut ns, &mut gps, &mut page, &mut rng));
        assert_eq!(page, 2);
    }

    #[test]
    fn xp10_autopilot_and_transponder_3d_commands_1to1() {
        let mut st = Xp10AutopilotXpdrState::default();
        assert_eq!(st.squawk_code, 1200);
        assert!(execute_xp10_autopilot_xpdr_command("sim/transponder/transponder_thousands_up", &mut st));
        assert!(execute_xp10_autopilot_xpdr_command("sim/transponder/transponder_ones_down", &mut st));
        assert_eq!(st.squawk_code, 2207); // octal wrap 0 -> 7!
        assert!(execute_xp10_autopilot_xpdr_command("sim/transponder/transponder_ident", &mut st));
        assert!(st.xpdr_ident);
        assert!(execute_xp10_autopilot_xpdr_command("sim/autopilot/NAV", &mut st));
        assert!(st.nav_mode && !st.hdg_mode);
        assert!(execute_xp10_autopilot_xpdr_command("sim/autopilot/approach", &mut st));
        assert!(st.apr_mode);
    }

    #[test]
    fn xp10_universal_cockpit_command_registry() {
        let mut sw = Xp10SystemsSwitches::default();
        assert!(execute_xp10_universal_command("sim/lights/landing_lights_toggle", &mut sw));
        assert!(sw.landing);
        assert!(execute_xp10_universal_command("sim/fuel/fuel_pumps_tog", &mut sw));
        assert!(sw.fuel_pump);
        assert!(execute_xp10_universal_command("sim/instruments/barometer_up", &mut sw));
        assert!((sw.baro_inhg - 29.93).abs() < 1e-3);
        assert!(execute_xp10_universal_command("sim/instruments/barometer_2992", &mut sw));
        assert!((sw.baro_inhg - 29.92).abs() < 1e-3);
        assert!(!execute_xp10_universal_command("sim/unknown/noop", &mut sw));
    }

    #[test]
    fn xp10_dual_garmin_48_commands_and_direct_to() {
        let mut n1 = Xp10GarminUnitState::unit1_default();
        let mut n2 = Xp10GarminUnitState::unit2_default();
        let wpts = ["KSEA", "SEA", "PAE", "KPAE"];
        // Unit 1: toggle COM->VLOC knob, tune coarse/fine, open Direct-To, select PAE, press ENT
        assert!(n1.execute_command(1, "sim/GPS/g430n1_nav_com_tog", &wpts));
        assert!(n1.tune_nav_selected);
        let nav_before = n1.nav_stby_10khz;
        assert!(n1.execute_command(1, "sim/GPS/g430n1_coarse_up", &wpts));
        assert_eq!(n1.nav_stby_10khz, nav_before + 100);
        assert!(n1.execute_command(1, "sim/GPS/g430n1_direct", &wpts));
        assert_eq!(n1.page, 4);
        assert!(n1.execute_command(1, "sim/GPS/g430n1_page_up", &wpts));
        assert!(n1.execute_command(1, "sim/GPS/g430n1_page_up", &wpts));
        assert!(n1.execute_command(1, "sim/GPS/g430n1_ent", &wpts));
        assert_eq!(n1.active_direct_to.as_deref(), Some("PAE"));
        assert_eq!(n1.page, 1);
        // Unit 2 operates completely independently (PROC / VNAV / OBS / MSG)
        assert!(!n2.execute_command(2, "sim/GPS/g430n1_proc", &wpts));
        assert!(n2.execute_command(2, "sim/GPS/g430n2_proc", &wpts));
        assert_eq!(n2.page, 5);
        assert!(n2.execute_command(2, "sim/GPS/g430n2_obs", &wpts));
        assert!(n2.obs_mode);
        assert!(n2.execute_command(2, "sim/GPS/g430n2_vnav", &wpts));
        assert_eq!(n2.page, 6);
        assert!(n2.execute_command(2, "sim/GPS/g430n2_msg", &wpts));
        assert_eq!(n2.page, 7);
    }

    #[test]
    fn xp10_failure_matrix_triggers_and_fix_all() {
        let mut fm = Xp10FailureMatrix::default();
        assert_eq!(fm.count_failed(), 0);
        fm.set_mode("eng_1_fire", Xp10FailureMode::FailAtSpeed(80.0));
        fm.set_mode("vac_pump", Xp10FailureMode::FailAtTime(15.0));
        fm.evaluate(60.0, 10.0);
        assert!(!fm.is_failed("eng_1_fire") && !fm.is_failed("vac_pump"));
        fm.evaluate(85.0, 18.0);
        assert!(fm.is_failed("eng_1_fire") && fm.is_failed("vac_pump"));
        assert_eq!(fm.count_failed(), 2);
        fm.fix_all();
        assert_eq!(fm.count_failed(), 0);
    }

    #[test]
    fn xp10_weight_balance_cg_envelope_math() {
        let mut wb = Xp10WeightBalanceState::default();
        assert!(!wb.is_overweight());
        assert!((wb.cg_norm() - (12.4 / 24.0)).abs() < 1e-3);
        wb.fuel_left_kg = 90.0;
        wb.fuel_right_kg = 40.0;
        assert!((wb.lateral_imbalance_kg() - (-50.0)).abs() < 1e-3);
        wb.payload_kg = 350.0;
        assert!(wb.is_overweight());
    }

    #[test]
    fn xp10_global_airport_3nm_10nm_glideslope_spawn() {
        let mut st = Xp10GlobalAirportState::default();
        assert_eq!(st.filtered_indices().len(), 6);
        st.search_query = "paine".into();
        assert_eq!(st.filtered_indices(), vec![2]);
        let (_, alt3_m, _) = Xp10StartLocation::FinalApproach3Nm.compute_final_spawn_offset_m(160.0);
        let (_, alt10_m, _) = Xp10StartLocation::FinalApproach10Nm.compute_final_spawn_offset_m(160.0);
        let alt3_ft = alt3_m / 0.3048;
        let alt10_ft = alt10_m / 0.3048;
        assert!((alt3_ft - 955.0).abs() < 25.0, "3 nm 3-deg GS must be ~955 ft AGL (got {alt3_ft})");
        assert!((alt10_ft - 3185.0).abs() < 40.0, "10 nm 3-deg GS must be ~3185 ft AGL (got {alt10_ft})");
    }

    #[test]
    fn xp10_joystick_nullzone_and_response_curve() {
        assert_eq!(xp10_nullzone_curve(0.04, 0.05, 0.5), 0.0);
        assert_eq!(xp10_nullzone_curve(-0.04, 0.05, 0.5), 0.0);
        assert!((xp10_nullzone_curve(1.0, 0.05, 0.5) - 1.0).abs() < 1e-4);
        assert!((xp10_nullzone_curve(-1.0, 0.05, 0.5) + 1.0).abs() < 1e-4);
        let mid_lin = xp10_nullzone_curve(0.5, 0.0, 0.0);
        let mid_curve = xp10_nullzone_curve(0.5, 0.0, 0.8);
        assert!(mid_curve < mid_lin, "Non-linear curve must soften center sensitivity");
        assert_eq!(XP10_JOYSTICK_TABS.len(), 5);
    }

    #[test]
    fn xp10_date_time_utc_conversion_and_sun_phases() {
        let mut dt = Xp10DateTimeState::default();
        dt.local_hours = 18.75; // 18:45 PST (-8) -> 02:45Z
        dt.gmt_offset_hrs = -8.0;
        assert_eq!(dt.formatted_local(), "18:45");
        assert_eq!(dt.formatted_utc(), "02:45Z");
        assert_eq!(dt.sun_phase_label(), "Golden Hour / Sunset");
        dt.local_hours = 22.5;
        assert_eq!(dt.sun_phase_label(), "Night (LIT Active)");
        dt.local_hours = 6.25;
        assert_eq!(dt.sun_phase_label(), "Dawn / Sunrise");
    }

    #[test]
    fn xp10_sound_mixer_effective_gain_1to1() {
        let mut snd = Xp10SoundSettings::default();
        snd.master = 0.8;
        snd.engine_prop = 0.5;
        assert!((snd.effective_gain(snd.engine_prop) - 0.4).abs() < 1e-4);
        snd.enabled = false;
        assert_eq!(snd.effective_gain(snd.engine_prop), 0.0);
    }

    #[test]
    fn xp10_special_starts_catalog_and_params() {
        assert_eq!(Xp10SpecialStart::ALL.len(), 9);
        assert!(Xp10SpecialStart::AirDrop.initial_altitude_ft() >= 30_000.0);
        assert!(Xp10SpecialStart::ShuttleFinal.initial_ias_kts() >= 250.0);
        assert_eq!(Xp10SpecialStart::CarrierCatapult.initial_ias_kts(), 0.0);
        for s in Xp10SpecialStart::ALL {
            assert!(!s.label().is_empty());
        }
    }

    #[test]
    fn xp10_ai_aircraft_count_bounds_1to1() {
        let mut sit = Xp10SituationsState::default();
        assert_eq!(Xp10SituationsState::TAB_NAMES.len(), 3);
        sit.set_ai_count(25);
        assert_eq!(sit.ai_aircraft_count, 10);
        sit.set_ai_count(0);
        assert_eq!(sit.ai_aircraft_count, 0);
    }

    #[test]
    fn xp10_rendering_options_vram_and_fov_1to1() {
        let mut r = Xp10RenderingOptions::default();
        let high_vram = r.estimated_vram_mb();
        assert!(high_vram > 1200);
        r.texture_res = 0;
        r.hdr_rendering = false;
        r.objects = 0;
        assert!(r.estimated_vram_mb() < high_vram);
        r.lateral_fov_deg = 140.0;
        assert_eq!(r.clamped_fov_deg(), 100.0);
        r.lateral_fov_deg = 20.0;
        assert_eq!(r.clamped_fov_deg(), 45.0);
        assert!(r.visibility_distance_m() >= 12_000.0);
    }

    #[test]
    fn xp10_local_map_modes_and_reposition_math_1to1() {
        assert_eq!(Xp10LocalMapMode::ALL.len(), 4);
        assert!(Xp10LocalMapMode::Sectional.is_light_chart());
        assert!(Xp10LocalMapMode::LowEnroute.is_light_chart());
        assert!(!Xp10LocalMapMode::Textured.is_light_chart());
        assert!(!Xp10LocalMapMode::HighEnroute.is_light_chart());
        // Click 100 px right & 50 px up (negative Y = North = -Z) at 0.05 px/m -> +2000m E, -1000m N
        let (wx, wz) = local_map_screen_to_world_m(300.0, 150.0, 200.0, 200.0, 100.0, -500.0, 0.05);
        assert!((wx - 2100.0).abs() < 1e-2);
        assert!((wz - (-1500.0)).abs() < 1e-2);
    }
}
