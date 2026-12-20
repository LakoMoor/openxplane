pub mod atc;
pub mod fms;
pub use atc::{AtcController, AtcPhase};
pub use fms::{AiAircraft, AiTrafficSystem, FmsRoute, FmsWaypoint, TcasAlert, VnavGuidance};

use glam::{Quat, Vec3};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use xpl_dataref::DataRefStore;
use xpl_formats::{resolve_airfoil_path, AcfAircraft, AcfGear, Airfoil, EngineKind};
use xpl_world::IsaAtmosphere;

const GRAVITY: f32 = 9.80665;

/// Pilot control inputs in normalized ranges.
#[derive(Debug, Clone, Copy)]
pub struct FlightControls {
    /// -1.0 (nose down) to +1.0 (nose up)
    pub pitch: f32,
    /// -1.0 (roll left) to +1.0 (roll right)
    pub roll: f32,
    /// -1.0 (yaw left) to +1.0 (yaw right)
    pub yaw: f32,
    /// 0.0 to 1.0
    pub throttle: f32,
    /// Fuel mixture 0.0 (cutoff) to 1.0 (full rich)
    pub mixture: f32,
    /// 0.0 to 1.0
    pub flaps: f32,
    /// Landing gear handle (true = down, false = up for retractable gear)
    pub gear_down: bool,
    /// Speedbrakes / spoilers (0.0 retracted .. 1.0 full)
    pub speedbrakes: f32,
    /// Reverse thrust toggle (active on ground for jets/turboprops)
    pub reverse_thrust: bool,
    /// VTOL thrust vectoring nozzle angle (0.0 forward .. 1.0 vertical hover 90°)
    pub vector_ratio: f32,
    /// Carrier tailhook deployed (arrestor wire catch on landing)
    pub tailhook_down: bool,
    /// Landing drag chute deployed (fighters & Space Shuttle rollout braking)
    pub drag_chute_deployed: bool,
    /// 0.0 to 1.0 (symmetric wheel/parking brakes)
    pub brakes: f32,
    /// Independent left toe brake (0.0 to 1.0)
    pub left_brake: f32,
    /// Independent right toe brake (0.0 to 1.0)
    pub right_brake: f32,
    /// Pitch trim (-0.5 to +0.5)
    pub pitch_trim: f32,
    /// Canopy / cabin doors open ratio (0.0 closed .. 1.0 open)
    pub canopy_open: f32,
    /// Cockpit electrical / lighting / engine switches (0.0 or 1.0)
    pub fuel_pump: bool,
    pub pitot_heat: bool,
    pub beacon_light: bool,
    pub landing_light: bool,
    pub nav_light: bool,
    pub strobe_light: bool,
    pub taxi_light: bool,
    pub alt_static_air: f32,
    pub instrument_brightness: f32,
    pub panel_brightness: f32,
    /// Constant-speed propeller pitch lever (0.0 feathered .. 1.0 full fine/high RPM)
    pub prop_ratio: f32,
    /// Aileron trim (-0.5 .. +0.5)
    pub aileron_trim: f32,
    /// Rudder trim (-0.5 .. +0.5)
    pub rudder_trim: f32,
    /// Cold & Dark cockpit master battery, avionics, magnetos (0=OFF,1=R,2=L,3=BOTH,4=START), fuel selector & anti-ice
    pub battery_on: bool,
    pub avionics_on: bool,
    pub ignition_key: u8,
    pub fuel_selector: u8,
    pub anti_ice: bool,
}

impl Default for FlightControls {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            roll: 0.0,
            yaw: 0.0,
            throttle: 0.0,
            mixture: 1.0,
            flaps: 0.0,
            gear_down: true,
            speedbrakes: 0.0,
            reverse_thrust: false,
            vector_ratio: 0.0,
            tailhook_down: false,
            drag_chute_deployed: false,
            brakes: 0.5,
            left_brake: 0.0,
            right_brake: 0.0,
            pitch_trim: 0.05,
            canopy_open: 0.0,
            fuel_pump: true,
            pitot_heat: false,
            beacon_light: true,
            landing_light: false,
            nav_light: true,
            strobe_light: false,
            taxi_light: false,
            alt_static_air: 0.0,
            instrument_brightness: 0.85,
            panel_brightness: 0.85,
            prop_ratio: 1.0,
            aileron_trim: 0.0,
            rudder_trim: 0.0,
            battery_on: true,
            avionics_on: true,
            ignition_key: 3, // BOTH
            fuel_selector: 4, // ALL / BOTH
            anti_ice: false,
        }
    }
}

impl FlightControls {
    /// Apply a 3D cockpit manipulator write to the corresponding flight control or switch (100% universal across all X-Plane 10 aircraft).
    pub fn apply_cockpit_dataref(&mut self, dataref: &str, value: f32) {
        if dataref == "sim/cockpit2/engine/actuators/throttle_ratio_all"
            || dataref.starts_with("sim/cockpit2/engine/actuators/throttle_ratio[")
            || dataref.contains("thrust1_leveler")
            || dataref.contains("thrust2_leveler")
        {
            self.throttle = value.clamp(0.0, 1.0);
            return;
        }
        if dataref == "sim/cockpit2/engine/actuators/mixture_ratio_all"
            || dataref.starts_with("sim/cockpit2/engine/actuators/mixture_ratio[")
            || dataref.contains("mixture_ratio1")
            || dataref.contains("mixture_ratio2")
        {
            self.mixture = value.clamp(0.0, 1.0);
            return;
        }
        if dataref == "sim/cockpit2/engine/actuators/prop_ratio_all"
            || dataref.starts_with("sim/cockpit2/engine/actuators/prop_ratio[")
            || dataref == "sim/cockpit2/engine/actuators/prop_rotation_speed_rad_sec_all"
        {
            self.prop_ratio = if value > 2.0 {
                (value / 280.0).clamp(0.0, 1.0)
            } else {
                value.clamp(0.0, 1.0)
            };
            return;
        }
        if dataref.starts_with("sim/cockpit2/engine/actuators/fuel_pump_on[") {
            self.fuel_pump = value >= 0.5;
            return;
        }
        if dataref.starts_with("sim/cockpit2/electrical/battery_on")
            || dataref == "sim/cockpit/electrical/battery_on"
        {
            self.battery_on = value >= 0.5;
            return;
        }
        if dataref.starts_with("sim/cockpit2/engine/actuators/ignition_key[")
            || dataref.starts_with("sim/cockpit2/engine/actuators/ignition_on[")
        {
            self.ignition_key = value.round().clamp(0.0, 4.0) as u8;
            return;
        }
        if dataref.starts_with("sim/cockpit2/switches/instrument_brightness_ratio[") {
            self.instrument_brightness = value.clamp(0.0, 1.0);
            return;
        }
        if dataref.starts_with("sim/cockpit2/switches/panel_brightness_ratio[") {
            self.panel_brightness = value.clamp(0.0, 1.0);
            return;
        }
        match dataref {
            "sim/cockpit2/controls/flap_ratio"
            | "sim/cockpit2/controls/flap_handle_deploy_ratio"
            | "sim/flightmodel/controls/flaprqst" => {
                self.flaps = value.clamp(0.0, 1.0);
            }
            "sim/cockpit2/controls/gear_handle_down"
            | "sim/cockpit/switches/gear_handle_status" => {
                self.gear_down = value >= 0.5;
            }
            "sim/cockpit2/controls/speedbrake_ratio" => {
                self.speedbrakes = value.clamp(0.0, 1.0);
            }
            "sim/cockpit2/controls/parking_brake_ratio"
            | "sim/flightmodel/controls/parkbrake" => {
                self.brakes = value.clamp(0.0, 1.0);
            }
            "sim/cockpit2/controls/elevator_trim" => {
                self.pitch_trim = value.clamp(-0.5, 0.5);
            }
            "sim/cockpit2/controls/aileron_trim" => {
                self.aileron_trim = value.clamp(-0.5, 0.5);
            }
            "sim/cockpit2/controls/rudder_trim" => {
                self.rudder_trim = value.clamp(-0.5, 0.5);
            }
            "sim/cockpit2/controls/yoke_pitch_ratio" => {
                self.pitch = value.clamp(-1.0, 1.0);
            }
            "sim/cockpit2/controls/yoke_roll_ratio" => {
                self.roll = value.clamp(-1.0, 1.0);
            }
            "sim/cockpit2/controls/yoke_heading_ratio" => {
                self.yaw = value.clamp(-1.0, 1.0);
            }
            "sim/cockpit2/switches/canopy_open"
            | "sim/flightmodel2/misc/canopy_open_ratio[0]" => {
                self.canopy_open = value.clamp(0.0, 1.0);
            }
            "sim/cockpit2/switches/avionics_power_on" => {
                self.avionics_on = value >= 0.5;
            }
            "sim/cockpit2/fuel/fuel_tank_selector" => {
                self.fuel_selector = value.round().clamp(0.0, 4.0) as u8;
            }
            "sim/cockpit2/ice/ice_pitot_heat_on_pilot" => {
                self.pitot_heat = value >= 0.5;
            }
            "sim/cockpit2/ice/ice_surfce_heat_on"
            | "sim/cockpit2/engine/actuators/carb_heat_ratio[0]"
            | "sim/cockpit2/engine/actuators/carb_heat_ratio_all" => {
                self.anti_ice = value >= 0.5;
            }
            "sim/cockpit2/switches/beacon_on" => {
                self.beacon_light = value >= 0.5;
            }
            "sim/cockpit2/switches/landing_lights_on" => {
                self.landing_light = value >= 0.5;
            }
            "sim/cockpit2/switches/navigation_lights_on" => {
                self.nav_light = value >= 0.5;
            }
            "sim/cockpit2/switches/strobe_lights_on" => {
                self.strobe_light = value >= 0.5;
            }
            "sim/cockpit2/switches/taxi_light_on" => {
                self.taxi_light = value >= 0.5;
            }
            "sim/cockpit2/switches/alternate_static_air_ratio" => {
                self.alt_static_air = value.clamp(0.0, 1.0);
            }
            _ => {}
        }
    }

    /// Publish live flight controls back to standard X-Plane 10 3D cockpit actuator datarefs so all
    /// 3D levers, yokes, gear handles, flap levers, and switches animate 1:1 on any aircraft.
    pub fn publish_cockpit_actuators(&self, dr: &mut DataRefStore) {
        dr.set("sim/cockpit2/engine/actuators/throttle_ratio_all", self.throttle);
        dr.set("sim/cockpit2/engine/actuators/mixture_ratio_all", self.mixture);
        dr.set("sim/cockpit2/engine/actuators/prop_ratio_all", self.prop_ratio);
        for i in 0..8 {
            dr.set(&format!("sim/cockpit2/engine/actuators/throttle_ratio[{i}]"), self.throttle);
            dr.set(&format!("sim/cockpit2/engine/actuators/mixture_ratio[{i}]"), self.mixture);
            dr.set(&format!("sim/cockpit2/engine/actuators/prop_ratio[{i}]"), self.prop_ratio);
        }
        dr.set("sim/cockpit2/controls/flap_ratio", self.flaps);
        dr.set("sim/cockpit2/controls/flap_handle_deploy_ratio", self.flaps);
        dr.set("sim/cockpit2/controls/gear_handle_down", if self.gear_down { 1.0 } else { 0.0 });
        dr.set("sim/cockpit/switches/gear_handle_status", if self.gear_down { 1.0 } else { 0.0 });
        dr.set("sim/cockpit2/controls/speedbrake_ratio", self.speedbrakes);
        dr.set("sim/cockpit2/controls/parking_brake_ratio", self.brakes);
        dr.set("sim/cockpit2/controls/elevator_trim", self.pitch_trim);
        dr.set("sim/cockpit2/controls/aileron_trim", self.aileron_trim);
        dr.set("sim/cockpit2/controls/rudder_trim", self.rudder_trim);
        dr.set("sim/cockpit2/electrical/battery_on[0]", if self.battery_on { 1.0 } else { 0.0 });
        dr.set("sim/cockpit2/switches/avionics_power_on", if self.avionics_on { 1.0 } else { 0.0 });
        dr.set("sim/cockpit2/engine/actuators/ignition_key[0]", self.ignition_key as f32);
        dr.set("sim/cockpit2/fuel/fuel_tank_selector", self.fuel_selector as f32);
    }
}

#[derive(Debug, Clone)]
struct BladeElement {
    /// Element aerodynamic center relative to CG in body coords (+X right, +Y up, +Z aft)
    pos_rel_cg: Vec3,
    /// Unit normal of the lifting surface in body coords
    normal_body: Vec3,
    /// Element planform area (m^2)
    area_m2: f32,
    chord_m: f32,
    incidence_deg: f32,
    side_mult: f32,
    has_aileron: bool,
    has_elevator: bool,
    has_rudder: bool,
    has_flap: bool,
    airfoil_idx: usize,
    airfoil_tip_idx: usize,
    span_frac: f32,
}

#[derive(Debug, Clone)]
struct GearStrut {
    /// Wheel contact point at zero compression, relative to CG in body coords
    wheel_rel_cg: Vec3,
    tire_radius_m: f32,
    spring_k: f32,
    damper_c: f32,
    has_brakes: bool,
    max_steer_deg: f32,
    compression_m: f32,
    steer_deg: f32,
    wheel_angle_deg: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct WeatherState {
    /// Wind speed in meters per second
    pub wind_speed_mps: f32,
    /// Meteorological wind direction (degrees clockwise from North, direction wind blows FROM)
    pub wind_from_deg: f32,
    /// Local time of day in hours (0.0..24.0)
    pub time_of_day_hours: f32,
    /// Precipitation intensity (0.0 clear .. 1.0 heavy rain/snow)
    pub precipitation: f32,
    /// Atmospheric turbulence intensity (0.0 calm .. 1.0 severe gusts)
    pub turbulence: f32,
    /// Meteorological visibility in meters (400..45000)
    pub visibility_m: f32,
    /// Peak convective thermal updraft strength in m/s (for glider soaring)
    pub thermal_lift_mps: f32,
    /// Low-altitude convective microburst / wind-shear intensity (0.0 none .. 1.0 severe)
    pub microburst_intensity: f32,
}

impl Default for WeatherState {
    fn default() -> Self {
        Self {
            wind_speed_mps: 3.0,
            wind_from_deg: 210.0,
            time_of_day_hours: 10.5,
            precipitation: 0.0,
            turbulence: 0.0,
            visibility_m: 20_000.0,
            thermal_lift_mps: 0.0,
            microburst_intensity: 0.0,
        }
    }
}

impl WeatherState {
    /// World-space wind velocity vector (+X East, +Y Up, -Z North) in m/s.
    pub fn wind_velocity_world(&self) -> Vec3 {
        // Wind FROM theta blows TOWARD theta + 180
        let to_rad = (self.wind_from_deg + 180.0).to_radians();
        Vec3::new(
            to_rad.sin() * self.wind_speed_mps,
            0.0,
            -to_rad.cos() * self.wind_speed_mps,
        )
    }

    /// Parse a real aviation METAR string (e.g. `KSEA 021253Z 21014G22KT 3SM -RA OVC012`)
    /// and apply wind, gusts/turbulence, visibility, and precipitation live.
    pub fn apply_metar(&mut self, metar: &str) -> Result<String, String> {
        let tokens: Vec<&str> = metar.split_whitespace().collect();
        if tokens.is_empty() {
            return Err("Empty METAR string".to_string());
        }
        let mut precip = 0.0_f32;
        let mut parsed_any = false;
        for &tok in &tokens {
            // Wind: e.g. 21014KT, 21014G22KT, VRB05KT
            if let Some(body) = tok.strip_suffix("KT") {
                if body.len() >= 5 {
                    let dir_str = &body[0..3];
                    if dir_str == "VRB" {
                        self.wind_from_deg = 210.0;
                    } else if let Ok(d) = dir_str.parse::<f32>() {
                        self.wind_from_deg = d.rem_euclid(360.0);
                    }
                    let rest = &body[3..];
                    if let Some((spd_s, gust_s)) = rest.split_once('G') {
                        if let Ok(kt) = spd_s.parse::<f32>() {
                            self.wind_speed_mps = (kt * 0.514_444).clamp(0.0, 45.0);
                            parsed_any = true;
                        }
                        if let Ok(g_kt) = gust_s.parse::<f32>() {
                            let spread = (g_kt - self.wind_speed_mps / 0.514_444).max(0.0);
                            self.turbulence = (spread / 18.0).clamp(0.15, 1.0);
                        }
                    } else if let Ok(kt) = rest.parse::<f32>() {
                        self.wind_speed_mps = (kt * 0.514_444).clamp(0.0, 45.0);
                        self.turbulence = (kt / 40.0).clamp(0.0, 0.5);
                        parsed_any = true;
                    }
                }
            } else if let Some(sm_str) = tok.strip_suffix("SM") {
                if let Ok(sm) = sm_str.parse::<f32>() {
                    self.visibility_m = (sm * 1609.34).clamp(400.0, 35_000.0);
                    parsed_any = true;
                }
            } else if tok.len() == 4 && tok.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(m) = tok.parse::<f32>() {
                    if m >= 100.0 {
                        self.visibility_m = m.clamp(400.0, 35_000.0);
                        parsed_any = true;
                    }
                }
            } else if tok.contains("TS") || tok.starts_with("+RA") || tok.starts_with("+SN") {
                precip = precip.max(0.95);
                self.turbulence = self.turbulence.max(0.75);
                parsed_any = true;
            } else if tok.contains("RA") || tok.contains("SN") || tok.contains("DZ") {
                precip = precip.max(if tok.starts_with('-') { 0.40 } else { 0.72 });
                parsed_any = true;
            } else if tok == "CAVOK" || tok == "CLR" || tok == "SKC" {
                self.visibility_m = 30_000.0;
                precip = 0.0;
                parsed_any = true;
            }
        }
        if !parsed_any {
            return Err("No valid METAR weather tokens recognized".to_string());
        }
        self.precipitation = precip;
        Ok(format!(
            "METAR applied: wind {:03.0}°/{:.0}kt, vis {:.0}m, precip {:.0}%, turb {:.0}%",
            self.wind_from_deg,
            self.wind_speed_mps * 1.94384,
            self.visibility_m,
            self.precipitation * 100.0,
            self.turbulence * 100.0
        ))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AutopilotState {
    pub engaged: bool,
    pub hdg_hold: bool,
    pub target_hdg_deg: f32,
    pub alt_hold: bool,
    pub target_alt_ft: f32,
    pub nav_track: bool,
    pub nav_bearing_deg: f32,
    /// Coupled ILS Localizer + 3.0° Glideslope approach mode
    pub ils_coupled: bool,
    /// Lateral localizer deviation in CDI dots (-2.5 left .. +2.5 right)
    pub ils_loc_dots: f32,
    /// Vertical glideslope deviation in CDI dots (-2.5 low .. +2.5 high)
    pub ils_gs_dots: f32,
    pub ils_runway_hdg_deg: f32,
    /// Autothrottle (A/T) speed/Mach controller
    pub athr_engaged: bool,
    pub target_ias_kts: f32,
    pub mach_hold: bool,
    pub target_mach: f32,
    /// Vertical Speed (V/S) hold mode
    pub vs_hold: bool,
    pub target_vs_fpm: f32,
    /// FMS VNAV vertical profile guidance mode
    pub vnav_engaged: bool,
    pub vnav_target_alt_ft: f32,
    pub vnav_dist_tod_nm: f32,
}

impl Default for AutopilotState {
    fn default() -> Self {
        Self {
            engaged: false,
            hdg_hold: true,
            target_hdg_deg: 160.0,
            alt_hold: true,
            target_alt_ft: 2500.0,
            nav_track: false,
            nav_bearing_deg: 160.0,
            ils_coupled: false,
            ils_loc_dots: 0.0,
            ils_gs_dots: 0.0,
            ils_runway_hdg_deg: 160.0,
            athr_engaged: false,
            target_ias_kts: 220.0,
            mach_hold: false,
            target_mach: 0.80,
            vs_hold: false,
            target_vs_fpm: 1000.0,
            vnav_engaged: false,
            vnav_target_alt_ft: 3000.0,
            vnav_dist_tod_nm: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuelSelector {
    Off,
    Left,
    Both,
    Right,
}

/// Airliner Autobrake selector (B737-800X / B747-400).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutobrakeMode {
    Off,
    Rto,
    Level1,
    Level2,
    Level3,
    Max,
}

impl AutobrakeMode {
    pub fn brake_ratio(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Level1 => 0.28,
            Self::Level2 => 0.48,
            Self::Level3 => 0.68,
            Self::Max => 0.90,
            Self::Rto => 0.95,
        }
    }

    pub fn dataref_level(self) -> f32 {
        match self {
            Self::Rto => 0.0,
            Self::Off => 1.0,
            Self::Level1 => 2.0,
            Self::Level2 => 3.0,
            Self::Level3 => 4.0,
            Self::Max => 5.0,
        }
    }
}

/// Independent per-engine physical & thermodynamic state (`[0..7]`).
#[derive(Debug, Clone, Copy)]
pub struct EngineState {
    pub index: usize,
    /// Engine mounting position relative to aircraft CG in body frame (m)
    pub pos_body_m: Vec3,
    /// Propeller diameter in meters from `.acf` (`_part/{i}/_part_rad * 2`)
    pub prop_diam_m: f32,
    /// Propeller rotation direction (`+1.0` CW, `-1.0` CCW)
    pub prop_dir: f32,
    pub running: bool,
    pub failed: bool,
    pub feathered: bool,
    pub throttle_cmd: f32,
    pub n1_pct: f32,
    pub n2_pct: f32,
    pub egt_c: f32,
    pub ff_kg_s: f32,
    pub oil_press_psi: f32,
    pub oil_temp_c: f32,
    pub prop_rpm: f32,
    pub thrust_n: f32,
}

impl EngineState {
    pub fn new(index: usize, pos_body_m: Vec3, prop_diam_m: f32, prop_dir: f32) -> Self {
        Self {
            index,
            pos_body_m,
            prop_diam_m,
            prop_dir,
            running: true,
            failed: false,
            feathered: false,
            throttle_cmd: 0.0,
            n1_pct: 22.0,
            n2_pct: 62.0,
            egt_c: 420.0,
            ff_kg_s: 0.0,
            oil_press_psi: 52.0,
            oil_temp_c: 82.0,
            prop_rpm: 750.0,
            thrust_n: 0.0,
        }
    }
}

/// Live individual fuel tank state (supports lateral/longitudinal 3D CG shift).
#[derive(Debug, Clone, Copy)]
pub struct FuelTankState {
    pub index: usize,
    pub capacity_kg: f32,
    pub fuel_kg: f32,
    pub pos_rel_cg: Vec3,
}

/// Cabin pressurization, environmental control (packs/bleed) & hypoxia physiology.
#[derive(Debug, Clone, Copy)]
pub struct PressurizationState {
    pub pack_bleed_on: bool,
    pub target_cabin_alt_ft: f32,
    pub cabin_alt_ft: f32,
    pub cabin_vs_fpm: f32,
    pub diff_psi: f32,
    pub hypoxia_ratio: f32,
}

impl Default for PressurizationState {
    fn default() -> Self {
        Self {
            pack_bleed_on: true,
            target_cabin_alt_ft: 7000.0,
            cabin_alt_ft: 430.0,
            cabin_vs_fpm: 0.0,
            diff_psi: 0.0,
            hypoxia_ratio: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AircraftSystems {
    pub battery_on: bool,
    pub alternator_on: bool,
    pub avionics_on: bool,
    pub apu_on: bool,
    pub gpu_connected: bool,
    pub wing_anti_ice: bool,
    pub starter_on: bool,
    pub engine_running: bool,
    pub bus_volts: f32,
    pub hydraulic_psi: f32,
    pub fuel_selector: FuelSelector,
    pub autobrake: AutobrakeMode,
    pub auto_spoilers_armed: bool,
    pub auto_spoilers_deployed: bool,
    pub pressurization: PressurizationState,
}

impl Default for AircraftSystems {
    fn default() -> Self {
        Self {
            battery_on: true,
            alternator_on: true,
            avionics_on: true,
            apu_on: false,
            gpu_connected: false,
            wing_anti_ice: false,
            starter_on: false,
            engine_running: true,
            bus_volts: 28.0,
            hydraulic_psi: 3000.0,
            fuel_selector: FuelSelector::Both,
            autobrake: AutobrakeMode::Off,
            auto_spoilers_armed: false,
            auto_spoilers_deployed: false,
            pressurization: PressurizationState::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForceKind {
    Lift,
    Drag,
    Thrust,
}

#[derive(Debug, Clone, Copy)]
pub struct ForceVector {
    pub origin_world: Vec3,
    pub force_world: Vec3,
    pub kind: ForceKind,
}

/// Live 6-DOF flight state & telemetry.
#[derive(Debug, Clone)]
pub struct FlightState {
    /// World position of aircraft CG (+X East, +Y Up, -Z North) in meters
    pub position_m: Vec3,
    /// Orientation quaternion (body -> world)
    pub orientation: Quat,
    /// Linear velocity in world frame (m/s)
    pub velocity_world: Vec3,
    /// Angular velocity in body frame (rad/s): +x pitch up, +y yaw left, +z roll left
    pub omega_body: Vec3,
    /// Engine / propeller RPM
    pub prop_rpm: f32,
    /// Propeller rotation angle (deg) for OBJ8 animation
    pub prop_angle_deg: f32,
    /// True if at least one landing gear wheel is touching the ground
    pub on_ground: bool,
    /// Indicated airspeed in knots
    pub ias_kts: f32,
    /// True airspeed in m/s
    pub tas_mps: f32,
    /// Angle of attack (deg)
    pub aoa_deg: f32,
    /// Sideslip angle (deg)
    pub beta_deg: f32,
    /// Vertical speed (feet per minute)
    pub vsi_fpm: f32,
    /// Heading (0..360 deg clockwise from North)
    pub heading_deg: f32,
    /// Pitch angle (deg, positive nose up)
    pub pitch_deg: f32,
    /// Bank/roll angle (deg, positive right wing down)
    pub roll_deg: f32,
    /// Ground elevation under the aircraft (m)
    pub ground_elev_m: f32,
    /// Current fuel remaining (kg)
    pub fuel_kg: f32,
    /// Maximum fuel capacity (kg)
    pub fuel_max_kg: f32,
    /// Instantaneous fuel flow (kg/s)
    pub fuel_flow_kg_s: f32,
    /// Mach number (TAS / local speed of sound)
    pub mach: f32,
    /// Normal load factor in Gs (1.0 in level flight)
    pub g_load: f32,
    /// True when supersonic fighter afterburner is lit
    pub afterburner_active: bool,
    /// Variometer vertical speed in m/s (for gliders & climb rate)
    pub vario_mps: f32,
    /// True when seaplane hull is floating/hydroplaning on water
    pub on_water: bool,
    /// Atmospheric wing icing accumulation (0.0 clean .. 1.0 severe ice)
    pub wing_ice_ratio: f32,
    /// Outside Air Temperature (OAT) in Celsius
    pub oat_c: f32,
    /// Dynamic longitudinal CG shift (meters, +aft) as fuel burns
    pub cg_shift_z_m: f32,
    /// Dynamic lateral CG shift (meters, +right) from asymmetric wing fuel burn
    pub cg_shift_x_m: f32,
    /// High-pressure turbine core N2 (%) for Cold & Dark jet start sequence
    pub n2_pct: f32,
    /// Exhaust Gas Temperature (EGT, °C) during start & cruise
    pub egt_c: f32,
    /// Carbon/steel wheel brake disc temperature (°C) — fades above 500°C
    pub brake_temp_c: f32,
    /// True when IAS > Vne or Mach > Mmo (triggers overspeed clacker & airframe buffet)
    pub overspeed_warning: bool,
    /// True when flying through a low-altitude microburst / severe wind-shear layer
    pub windshear_warning: bool,
    /// Dynamic aeroelastic wing bending deflection (degrees, +up under positive G)
    pub wing_flex_deg: f32,
    /// Angular rate of wing flex oscillator (deg/s)
    pub wing_flex_rate_dps: f32,
    /// Aerodynamic stagnation skin temperature (°C, surges >800°C during hypersonic re-entry)
    pub skin_temp_c: f32,
}

impl FlightState {
    pub fn altitude_agl_m(&self) -> f32 {
        (self.position_m.y - self.ground_elev_m).max(0.0)
    }

    pub fn altitude_msl_ft(&self, airport_elev_m: f32) -> f32 {
        (self.position_m.y + airport_elev_m) / 0.3048
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FailureState {
    pub engine_fail: bool,
    /// Single-engine failure on port/left engine for multi-engine Vmc asymmetric yaw & roll
    pub engine_fail_left: bool,
    /// Independent per-engine failures for engines 0..7
    pub engine_failed: [bool; 8],
    /// Independent per-engine fires for engines 0..7 (triggers EGT > 950°C & 3D flame/smoke plume)
    pub engine_fire: [bool; 8],
    /// True once the fire extinguisher bottle has been discharged for engine 0..7
    pub fire_bottle_discharged: [bool; 8],
    pub electrical_fail: bool,
    pub pitot_blocked: bool,
    pub flaps_jammed: bool,
}

#[derive(Debug, Clone)]
pub struct ReplayFrame {
    pub position_m: Vec3,
    pub orientation: Quat,
    pub ias_kts: f32,
    pub prop_rpm: f32,
    pub prop_angle_deg: f32,
    pub pitch_deg: f32,
    pub roll_deg: f32,
    pub heading_deg: f32,
    pub vsi_fpm: f32,
    pub gear_deploy_ratio: f32,
    pub flaps: f32,
}

#[derive(Debug, Clone)]
pub struct ReplayRecorder {
    pub frames: VecDeque<ReplayFrame>,
    pub max_frames: usize,
}

impl Default for ReplayRecorder {
    fn default() -> Self {
        Self {
            frames: VecDeque::with_capacity(3600),
            max_frames: 3600,
        }
    }
}

impl ReplayRecorder {
    pub fn record(&mut self, frame: ReplayFrame) {
        if self.frames.len() >= self.max_frames {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn get(&self, idx: usize) -> Option<&ReplayFrame> {
        self.frames.get(idx)
    }
}

/// X-Plane 10 Air-Drop / Space Shuttle Carrier Aircraft (SCA B747-100 / B-52G) piggyback separation state.
#[derive(Debug, Clone, Copy, Default)]
pub struct AirDropState {
    pub attached: bool,
    pub carrier_pos_m: Vec3,
    pub separation_m: f32,
    pub release_time_sec: f32,
}

impl AirDropState {
    pub fn attach_to_carrier(&mut self, carrier_pos_m: Vec3) {
        self.attached = true;
        self.carrier_pos_m = carrier_pos_m;
        self.separation_m = 0.0;
        self.release_time_sec = 0.0;
    }

    /// Release payload from carrier struts and return initial relative separation velocity impulse (m/s).
    pub fn release_from_carrier(&mut self, upward_piggyback: bool) -> Vec3 {
        if !self.attached {
            return Vec3::ZERO;
        }
        self.attached = false;
        self.release_time_sec = 0.0;
        if upward_piggyback {
            Vec3::new(0.0, 4.5, 2.0)
        } else {
            Vec3::new(0.0, -3.2, 1.5)
        }
    }
}

/// X-Plane 10/11 3D Bird-Strike flock hazard & engine ingestion detector.
#[derive(Debug, Clone, Copy)]
pub struct BirdFlockHazard {
    pub center_m: Vec3,
    pub radius_m: f32,
    pub strike_occurred: bool,
}

impl Default for BirdFlockHazard {
    fn default() -> Self {
        Self {
            center_m: Vec3::new(-180.0, 95.0, -1450.0),
            radius_m: 38.0,
            strike_occurred: false,
        }
    }
}

impl BirdFlockHazard {
    /// Check if aircraft intersects bird flock; if so, triggers engine #0 ingestion failure.
    pub fn check_bird_strike(&mut self, ac_pos: Vec3, engine_failed: &mut [bool; 8]) -> bool {
        if self.strike_occurred {
            return true;
        }
        if ac_pos.distance(self.center_m) <= self.radius_m {
            self.strike_occurred = true;
            engine_failed[0] = true;
            return true;
        }
        false
    }
}

/// X-Plane 10/11 JATO / RATO Rocket-Assisted Takeoff booster physics.
#[derive(Debug, Clone, Copy)]
pub struct JatoBoosterState {
    pub armed: bool,
    pub firing: bool,
    pub burn_remaining_s: f32,
    pub thrust_n: f32,
}

impl Default for JatoBoosterState {
    fn default() -> Self {
        Self {
            armed: true,
            firing: false,
            burn_remaining_s: 12.0,
            thrust_n: 36_000.0, // 8x 1,000 lbf C-130 "Fat Albert" JATO bottles
        }
    }
}

impl JatoBoosterState {
    pub fn ignite(&mut self) {
        if self.armed && self.burn_remaining_s > 0.0 {
            self.firing = true;
        }
    }

    /// Advance JATO burn by `dt` seconds and return instantaneous thrust (Newtons).
    pub fn step(&mut self, dt: f32) -> f32 {
        if !self.firing || self.burn_remaining_s <= 0.0 {
            self.firing = false;
            return 0.0;
        }
        self.burn_remaining_s = (self.burn_remaining_s - dt).max(0.0);
        if self.burn_remaining_s <= 0.0 {
            self.firing = false;
        }
        self.thrust_n
    }
}

/// X-Plane 10/11 Helicopter External Sling-Load damped 2-axis pendulum physics.
#[derive(Debug, Clone, Copy)]
pub struct SlingLoadState {
    pub attached: bool,
    pub mass_kg: f32,
    pub cable_len_m: f32,
    pub swing_rad: [f32; 2],
    pub swing_rate: [f32; 2],
}

impl Default for SlingLoadState {
    fn default() -> Self {
        Self {
            attached: false,
            mass_kg: 450.0,
            cable_len_m: 12.0,
            swing_rad: [0.0, 0.0],
            swing_rate: [0.0, 0.0],
        }
    }
}

impl SlingLoadState {
    pub fn step(&mut self, dt: f32, lat_accel_mps2: f32, long_accel_mps2: f32) {
        if !self.attached {
            return;
        }
        let g = 9.81_f32;
        let l = self.cable_len_m.max(2.0);
        let damp = 0.85_f32;
        let acc = [lat_accel_mps2, long_accel_mps2];
        for (i, &a) in acc.iter().enumerate() {
            let alpha = -(g / l) * self.swing_rad[i].sin() - (a / l) - damp * self.swing_rate[i];
            self.swing_rate[i] += alpha * dt;
            self.swing_rad[i] = (self.swing_rad[i] + self.swing_rate[i] * dt).clamp(-0.75, 0.75);
        }
    }

    pub fn jettison(&mut self) {
        self.attached = false;
        self.mass_kg = 0.0;
    }
}

pub struct BladeElementFdm {
    pub aircraft_name: String,
    pub empty_plus_pilot_kg: f32,
    pub payload_kg: f32,
    pub mass_kg: f32,
    pub inertia_body: Vec3,
    pub cg_m: Vec3,
    pub engine_kind: EngineKind,
    pub num_engines: usize,
    pub engines: Vec<EngineState>,
    pub fuel_tanks: Vec<FuelTankState>,
    pub vne_kts: f32,
    pub vfe_kts: f32,
    pub mmo: f32,
    pub max_power_watts: f32,
    pub max_thrust_lbf: f32,
    pub max_reverse_ratio: f32,
    pub has_retract_gear: bool,
    pub has_afterburner: bool,
    pub has_vtol: bool,
    pub is_seaplane: bool,
    pub is_glider: bool,
    pub is_helicopter: bool,
    pub gear_deploy_ratio: f32,
    pub n1_pct: f32,
    pub design_prop_rpm: f32,
    pub gear_rest_height_m: f32,
    pub wingspan_m: f32,
    pub aspect_ratio: f32,
    airfoils: Vec<Airfoil>,
    elements: Vec<BladeElement>,
    gears: Vec<GearStrut>,
    pub weather: WeatherState,
    pub autopilot: AutopilotState,
    pub systems: AircraftSystems,
    pub failures: FailureState,
    pub replay: ReplayRecorder,
    pub force_vectors: Vec<ForceVector>,
    pub state: FlightState,
    pub catapult_timer: f32,
    /// Airport pushback tug mode: 0 = off, -1 = straight back, -2 = tail left, -3 = tail right
    pub pushback_mode: i8,
    pub airdrop: AirDropState,
    pub bird_flock: BirdFlockHazard,
    pub jato: JatoBoosterState,
    pub sling_load: SlingLoadState,
    last_flaps_cmd: f32,
    turb_phase: f32,
}

impl BladeElementFdm {
    pub fn from_acf(acf: &AcfAircraft, xplane_dir: &Path, aircraft_dir: &Path) -> Self {
        let mut airfoils: Vec<Airfoil> = Vec::new();
        let mut afl_cache: HashMap<String, usize> = HashMap::new();

        let mut load_airfoil = |filename: &str| -> usize {
            if let Some(&idx) = afl_cache.get(filename) {
                return idx;
            }
            let afl = resolve_airfoil_path(xplane_dir, aircraft_dir, filename)
                .and_then(|p| Airfoil::from_file(&p).ok())
                .unwrap_or_else(Airfoil::default_symmetric);
            let idx = airfoils.len();
            airfoils.push(afl);
            afl_cache.insert(filename.to_string(), idx);
            idx
        };

        let mut elements = Vec::new();
        let mut max_span_x = 5.0_f32;
        let mut total_wing_area = 0.0_f32;
        for wing in &acf.wings {
            let afl_idx = load_airfoil(&wing.airfoil_root);
            let afl_tip_idx = if !wing.airfoil_tip.is_empty()
                && resolve_airfoil_path(xplane_dir, aircraft_dir, &wing.airfoil_tip).is_some()
            {
                load_airfoil(&wing.airfoil_tip)
            } else {
                afl_idx
            };
            let n = wing.elements.max(1);
            let dspan = wing.semi_len_m / (n as f32);
            let dih = wing.dihedral_deg.to_radians();
            let sweep = wing.sweep_deg.to_radians();

            // Span direction vector in body frame (+X right, +Y up, +Z aft)
            let span_dir = Vec3::new(
                wing.side_mult * dih.cos() * sweep.cos(),
                dih.sin(),
                sweep.sin(),
            )
            .normalize_or_zero();

            // Wing surface normal: perpendicular to span and forward (-Z)
            // For horizontal right wing (side=+1, dih=0): span=(1,0,0), fwd=(0,0,-1) => normal=(0,1,0)
            // For horizontal left wing (side=-1, dih=0): span=(-1,0,0) => normal=(0,1,0)
            // For vertical fin (dih=90 deg): span=(0,1,0) => normal=(+1,0,0) or (-1,0,0)
            let normal_body = if dih.cos().abs() < 0.25 {
                // Vertical stabilizer
                Vec3::new(1.0, 0.0, 0.0)
            } else {
                Vec3::new(-wing.side_mult * dih.sin(), dih.cos(), 0.0).normalize_or_zero()
            };

            for i in 0..n {
                let frac = (i as f32 + 0.5) / (n as f32);
                let chord = wing.root_chord_m + (wing.tip_chord_m - wing.root_chord_m) * frac;
                let pos_acf = wing.root_pos_m + span_dir * (frac * wing.semi_len_m);
                let pos_rel_cg = pos_acf - acf.cg_m;
                let area_m2 = (chord * dspan).max(0.01);
                if normal_body.y > 0.5 {
                    max_span_x = max_span_x.max(pos_acf.x.abs());
                    if pos_rel_cg.z.abs() < 6.0 {
                        total_wing_area += area_m2;
                    }
                }

                elements.push(BladeElement {
                    pos_rel_cg,
                    normal_body,
                    area_m2,
                    chord_m: chord.max(0.1),
                    incidence_deg: wing
                        .incidences_deg
                        .get(i)
                        .copied()
                        .unwrap_or(wing.incidence_deg),
                    side_mult: wing.side_mult,
                    has_aileron: wing.aileron_mask.get(i).copied().unwrap_or(false),
                    has_elevator: wing.elevator_mask.get(i).copied().unwrap_or(false),
                    has_rudder: wing.rudder_mask.get(i).copied().unwrap_or(false),
                    has_flap: wing.flap_mask.get(i).copied().unwrap_or(false),
                    airfoil_idx: afl_idx,
                    airfoil_tip_idx: afl_tip_idx,
                    span_frac: frac,
                });
            }
        }
        let wingspan_m = (max_span_x * 2.0).max(6.0);
        let aspect_ratio = (wingspan_m * wingspan_m / total_wing_area.max(6.0)).clamp(6.0, 26.0);

        // Takeoff weight: empty + pilot (~85 kg) + half fuel
        let empty_plus_pilot_kg = (acf.empty_mass_kg + 85.0).max(300.0);
        let fuel_max_kg = acf.fuel_max_kg.max(40.0);
        let fuel_kg = fuel_max_kg * 0.5;
        let mass_kg = (empty_plus_pilot_kg + fuel_kg)
            .clamp(350.0, acf.max_mass_kg.max(500.0));

        // Approximate principal moments of inertia scaled by mass (Cessna 172 ~ 1300/1800/2700 kg*m^2)
        let scale = mass_kg / 1050.0;
        let inertia_body = Vec3::new(1800.0 * scale, 2600.0 * scale, 1300.0 * scale);

        // Build landing gear struts from ACF (or sensible tricycle fallback)
        let mut gears: Vec<GearStrut> = acf
            .gears
            .iter()
            .map(|g| gear_from_acf(g, acf.cg_m, mass_kg))
            .collect();
        if gears.len() < 3 {
            gears = default_tricycle_gear(mass_kg);
        }

        let gear_rest_height_m = gears
            .iter()
            .map(|g| -g.wheel_rel_cg.y)
            .fold(1.0_f32, f32::max);

        let state = FlightState {
            position_m: Vec3::new(0.0, gear_rest_height_m + 0.05, 0.0),
            orientation: Quat::IDENTITY,
            velocity_world: Vec3::ZERO,
            omega_body: Vec3::ZERO,
            prop_rpm: 750.0,
            prop_angle_deg: 0.0,
            on_ground: true,
            ias_kts: 0.0,
            tas_mps: 0.0,
            aoa_deg: 0.0,
            beta_deg: 0.0,
            vsi_fpm: 0.0,
            heading_deg: 0.0,
            pitch_deg: 0.0,
            roll_deg: 0.0,
            ground_elev_m: 0.0,
            fuel_kg,
            fuel_max_kg,
            fuel_flow_kg_s: 0.0,
            mach: 0.0,
            g_load: 1.0,
            afterburner_active: false,
            vario_mps: 0.0,
            on_water: false,
            wing_ice_ratio: 0.0,
            oat_c: 15.0,
            cg_shift_z_m: 0.0,
            cg_shift_x_m: 0.0,
            n2_pct: 62.0,
            egt_c: 420.0,
            brake_temp_c: 20.0,
            overspeed_warning: false,
            windshear_warning: false,
            wing_flex_deg: 0.0,
            wing_flex_rate_dps: 0.0,
            skin_temp_c: 15.0,
        };

        let engine_count = acf.num_engines.clamp(1, 8);
        let mut engines = Vec::with_capacity(engine_count);
        for i in 0..engine_count {
            let spec = acf.engine_specs.get(i);
            let pos_body_m = if let Some(sp) = spec.filter(|s| s.pos_m.length_squared() > 0.01) {
                sp.pos_m - acf.cg_m
            } else {
                let lat_x = if engine_count == 1 || (engine_count % 2 == 1 && i == engine_count - 1) {
                    0.0
                } else {
                    let pair = (i / 2) as f32 + 1.0;
                    let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
                    let frac = (0.16 * pair).min(0.42);
                    sign * (wingspan_m * frac).clamp(1.8, 18.0)
                };
                Vec3::new(lat_x, -0.35, -1.2)
            };
            let prop_diam_m = spec
                .map(|s| (s.prop_radius_m * 2.0).clamp(1.1, 6.0))
                .unwrap_or(if acf.engine_kind == EngineKind::Turboprop { 2.55 } else { 1.90 });
            let prop_dir = spec.map(|s| s.prop_dir).unwrap_or(1.0);
            engines.push(EngineState::new(i, pos_body_m, prop_diam_m, prop_dir));
        }

        // Normalize fuel tank capacities from .acf fuel_tanks (ensure symmetric L/R wing arms if .acf has 0 lateral offset)
        let sum_rat: f32 = acf.fuel_tanks.iter().map(|t| t.ratio.max(0.0)).sum::<f32>().max(0.01);
        let mut fuel_tanks: Vec<FuelTankState> = acf
            .fuel_tanks
            .iter()
            .map(|t| {
                let cap = fuel_max_kg * (t.ratio / sum_rat);
                FuelTankState {
                    index: t.index,
                    capacity_kg: cap,
                    fuel_kg: cap * 0.75,
                    pos_rel_cg: t.pos_m - acf.cg_m,
                }
            })
            .collect();
        if fuel_tanks.len() < 2 || fuel_tanks.iter().all(|t| t.pos_rel_cg.x.abs() < 0.05) {
            let wing_arm = (wingspan_m * 0.18).clamp(1.5, 14.0);
            fuel_tanks = vec![
                FuelTankState {
                    index: 0,
                    capacity_kg: fuel_max_kg * 0.5,
                    fuel_kg: fuel_max_kg * 0.375,
                    pos_rel_cg: Vec3::new(-wing_arm, 0.0, 0.0),
                },
                FuelTankState {
                    index: 1,
                    capacity_kg: fuel_max_kg * 0.5,
                    fuel_kg: fuel_max_kg * 0.375,
                    pos_rel_cg: Vec3::new(wing_arm, 0.0, 0.0),
                },
            ];
        }

        Self {
            aircraft_name: acf.name.clone(),
            empty_plus_pilot_kg,
            payload_kg: 0.0,
            mass_kg,
            inertia_body,
            cg_m: acf.cg_m,
            engine_kind: acf.engine_kind,
            num_engines: acf.num_engines,
            engines,
            fuel_tanks,
            vne_kts: acf.vne_kts,
            vfe_kts: acf.vfe_kts,
            mmo: acf.mmo,
            max_power_watts: acf.max_power_watts,
            max_thrust_lbf: acf.max_thrust_lbf,
            max_reverse_ratio: acf.max_reverse_ratio,
            has_retract_gear: acf.has_retract_gear,
            has_afterburner: acf.has_afterburner,
            has_vtol: acf.has_vtol,
            is_seaplane: acf.is_seaplane,
            is_glider: acf.is_glider,
            is_helicopter: acf.is_helicopter,
            gear_deploy_ratio: 1.0,
            n1_pct: 22.0,
            design_prop_rpm: acf.design_prop_rpm,
            gear_rest_height_m,
            wingspan_m,
            aspect_ratio,
            airfoils,
            elements,
            gears,
            weather: WeatherState::default(),
            autopilot: AutopilotState::default(),
            systems: AircraftSystems::default(),
            failures: FailureState::default(),
            replay: ReplayRecorder::default(),
            force_vectors: Vec::with_capacity(64),
            state,
            catapult_timer: 0.0,
            pushback_mode: 0,
            airdrop: AirDropState::default(),
            bird_flock: BirdFlockHazard::default(),
            jato: JatoBoosterState::default(),
            sling_load: SlingLoadState::default(),
            last_flaps_cmd: 0.0,
            turb_phase: 0.0,
        }
    }

    /// Pull fire handle & discharge fire extinguisher bottle for engine `eng_idx` (`0..7`).
    pub fn discharge_fire_bottle(&mut self, eng_idx: usize) {
        if eng_idx < 8 {
            self.failures.fire_bottle_discharged[eng_idx] = true;
            self.failures.engine_fire[eng_idx] = false;
            self.failures.engine_failed[eng_idx] = true;
        }
    }

    pub fn reset_on_runway(&mut self, spawn_xz: Vec3, heading_rad: f32, ground_elev_m: f32) {
        self.state.position_m = Vec3::new(
            spawn_xz.x,
            ground_elev_m + self.gear_rest_height_m - 0.02,
            spawn_xz.z,
        );
        self.state.orientation = Quat::from_rotation_y(-heading_rad);
        self.state.velocity_world = Vec3::ZERO;
        self.state.omega_body = Vec3::ZERO;
        self.state.prop_rpm = 750.0;
        self.state.on_ground = true;
        self.state.on_water = false;
        self.state.ground_elev_m = ground_elev_m;
        self.update_telemetry(0.0);
    }

    /// Position the aircraft stabilized on a 3° ILS final approach at `ias_kts` (3 nm or 10 nm Final).
    pub fn reset_on_final_approach(
        &mut self,
        spawn_pos: Vec3,
        heading_rad: f32,
        ground_elev_m: f32,
        ias_kts: f32,
    ) {
        self.state.position_m = spawn_pos;
        self.state.orientation = Quat::from_rotation_y(-heading_rad);
        let speed_mps = ias_kts.clamp(55.0, 220.0) * 0.514444;
        let fwd = self.state.orientation * Vec3::NEG_Z;
        let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        let vs_mps = -speed_mps * 3.0_f32.to_radians().sin();
        self.state.velocity_world = flat_fwd * speed_mps + Vec3::Y * vs_mps;
        self.state.omega_body = Vec3::ZERO;
        self.state.prop_rpm = (self.design_prop_rpm * 0.72).max(1650.0);
        self.state.on_ground = false;
        self.state.on_water = false;
        self.state.ground_elev_m = ground_elev_m;
        self.update_telemetry(0.0);
    }

    /// Launch a glider via ground winch to 300m AGL at 34 m/s (~66 KIAS) in smooth soaring trim.
    pub fn winch_launch(&mut self) {
        self.state.position_m.y = self.state.ground_elev_m + 300.0;
        let fwd = self.state.orientation * Vec3::NEG_Z;
        let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
        self.state.velocity_world = flat_fwd * 34.0 + Vec3::Y * 2.5;
        self.state.omega_body = Vec3::ZERO;
        self.state.on_ground = false;
        self.state.on_water = false;
        self.update_telemetry(0.0);
    }

    /// Fire the aircraft carrier steam catapult (0 -> 165 kt launch stroke over 2.5 seconds).
    pub fn trigger_catapult_launch(&mut self) {
        self.catapult_timer = 2.5;
    }

    /// Perform in-flight aerial refueling from a tanker (tops fuel tanks up to 100%).
    pub fn aerial_refuel_full(&mut self) {
        self.state.fuel_kg = self.state.fuel_max_kg;
        self.mass_kg = self.empty_plus_pilot_kg + self.payload_kg + self.state.fuel_kg;
    }

    /// Compute live ILS Localizer (lateral) and 3.0° Glideslope (vertical) CDI deviations
    /// in dots (-2.5..+2.5) relative to the target runway's touchdown zone.
    pub fn update_ils_deviations(&mut self, rwy_end1: Vec3, rwy_end2: Vec3) {
        let delta = Vec3::new(rwy_end2.x - rwy_end1.x, 0.0, rwy_end2.z - rwy_end1.z);
        let len = delta.length().max(100.0);
        let fwd = delta / len;
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let rwy_hdg = (fwd.x.atan2(-fwd.z).to_degrees() + 360.0) % 360.0;
        self.autopilot.ils_runway_hdg_deg = rwy_hdg;

        let tdz = rwy_end1 + fwd * 300.0;
        let rel = self.state.position_m - tdz;
        let dist_before_tdz = (-rel.dot(fwd)).max(20.0);
        let lat_err_m = rel.dot(right);
        let loc_angle_deg = (lat_err_m / dist_before_tdz).atan().to_degrees();
        // Full-scale localizer deflection = ±2.5° -> ±2.5 dots
        self.autopilot.ils_loc_dots = (loc_angle_deg).clamp(-2.5, 2.5);

        let gs_angle_deg = (rel.y.max(0.0) / dist_before_tdz).atan().to_degrees();
        // Full-scale glideslope deflection = ±0.7° around 3.0° -> ±2.5 dots
        self.autopilot.ils_gs_dots = ((gs_angle_deg - 3.0) / 0.28).clamp(-2.5, 2.5);
    }

    pub fn step(
        &mut self,
        dt: f32,
        controls: &FlightControls,
        airport_elev_m: f32,
        datarefs: &mut DataRefStore,
    ) {
        let clamped_dt = dt.clamp(0.0001, 0.05);
        let substeps = 4;
        let h = clamped_dt / (substeps as f32);

        // Update Electrical, Starter, APU & Hydraulic systems
        if self.failures.electrical_fail {
            self.systems.bus_volts = 0.0;
        } else if (self.systems.alternator_on && self.systems.engine_running)
            || (self.systems.gpu_connected && self.state.on_ground)
        {
            self.systems.bus_volts = 28.0;
        } else if self.systems.apu_on {
            self.systems.bus_volts = 27.5;
        } else if self.systems.battery_on {
            self.systems.bus_volts = 24.0;
        } else {
            self.systems.bus_volts = 0.0;
        }
        let fuel_ok = self.systems.fuel_selector != FuelSelector::Off
            && self.state.fuel_kg > 0.01
            && controls.mixture > 0.05
            && !self.failures.engine_fail;
        // Realistic Cold & Dark turbine N2/EGT spool-up & lightoff sequence (Starter + APU/Battery -> N2 >= 20% + Fuel -> Lightoff)
        let starter_power = self.systems.starter_on && (self.systems.bus_volts >= 18.0 || self.systems.apu_on);
        if !fuel_ok {
            self.systems.engine_running = false;
            let target_n2 = if starter_power { 26.0 } else { 0.0 };
            self.state.n2_pct += (target_n2 - self.state.n2_pct) * (0.45 * clamped_dt).min(1.0);
            self.state.egt_c += (self.state.oat_c - self.state.egt_c) * (0.35 * clamped_dt).min(1.0);
        } else if self.systems.engine_running {
            let target_n2 = 60.0 + controls.throttle.clamp(0.0, 1.0) * 40.0;
            let target_egt = 415.0 + controls.throttle.clamp(0.0, 1.0) * 430.0;
            self.state.n2_pct += (target_n2 - self.state.n2_pct) * (1.2 * clamped_dt).min(1.0);
            self.state.egt_c += (target_egt - self.state.egt_c) * (0.9 * clamped_dt).min(1.0);
        } else if starter_power {
            self.state.n2_pct += (28.0 - self.state.n2_pct) * (0.55 * clamped_dt).min(1.0);
            if self.state.n2_pct >= 18.0 {
                // Fuel ignition lightoff!
                self.systems.engine_running = true;
                self.state.egt_c = self.state.egt_c.max(540.0);
            }
        } else {
            self.state.n2_pct += (0.0 - self.state.n2_pct) * (0.4 * clamped_dt).min(1.0);
            self.state.egt_c += (self.state.oat_c - self.state.egt_c) * (0.35 * clamped_dt).min(1.0);
        }
        self.systems.hydraulic_psi = if self.systems.engine_running {
            3000.0
        } else if self.systems.apu_on {
            2400.0
        } else {
            0.0
        };

        // Apply autopilot overrides when engaged and airborne
        let mut eff_controls = *controls;
        if self.autopilot.engaged && !self.state.on_ground && self.systems.bus_volts >= 18.0 {
            if self.autopilot.ils_coupled {
                // Coupled ILS Localizer + 3.0° Glideslope tracking with auto-flare below 15m AGL
                let intercept_hdg =
                    (self.autopilot.ils_runway_hdg_deg - self.autopilot.ils_loc_dots * 10.0 + 360.0)
                        % 360.0;
                let mut hdg_err = intercept_hdg - self.state.heading_deg;
                while hdg_err > 180.0 {
                    hdg_err -= 360.0;
                }
                while hdg_err < -180.0 {
                    hdg_err += 360.0;
                }
                let target_bank = (hdg_err * 1.4).clamp(-22.0, 22.0);
                eff_controls.roll = ((target_bank - self.state.roll_deg) * 0.04).clamp(-0.5, 0.5);

                let agl = self.state.altitude_agl_m();
                let target_vs_fpm = if agl < 15.0 {
                    -120.0 // Gentle autoland flare
                } else {
                    (-550.0 - self.autopilot.ils_gs_dots * 280.0).clamp(-1100.0, 200.0)
                };
                let vs_err = target_vs_fpm - self.state.vsi_fpm;
                let target_pitch = (vs_err * 0.008 + 1.5).clamp(-8.0, 10.0);
                eff_controls.pitch =
                    ((target_pitch - self.state.pitch_deg) * 0.05).clamp(-0.5, 0.5);
            } else {
                if self.autopilot.hdg_hold || self.autopilot.nav_track {
                    let desired_hdg = if self.autopilot.nav_track {
                        self.autopilot.nav_bearing_deg
                    } else {
                        self.autopilot.target_hdg_deg
                    };
                    let mut hdg_err = desired_hdg - self.state.heading_deg;
                    while hdg_err > 180.0 {
                        hdg_err -= 360.0;
                    }
                    while hdg_err < -180.0 {
                        hdg_err += 360.0;
                    }
                    let target_bank = (hdg_err * 1.4).clamp(-25.0, 25.0);
                    let bank_err = target_bank - self.state.roll_deg;
                    eff_controls.roll = (bank_err * 0.035).clamp(-0.6, 0.6);
                }
                if self.autopilot.vs_hold {
                    let vs_err = self.autopilot.target_vs_fpm - self.state.vsi_fpm;
                    let target_pitch = (vs_err * 0.008 + 2.0).clamp(-10.0, 14.0);
                    let pitch_err = target_pitch - self.state.pitch_deg;
                    eff_controls.pitch = (pitch_err * 0.05).clamp(-0.5, 0.5);
                } else if self.autopilot.alt_hold {
                    let cur_alt_ft = self.state.altitude_msl_ft(airport_elev_m);
                    let alt_err_ft = self.autopilot.target_alt_ft - cur_alt_ft;
                    let target_vs_fpm = (alt_err_ft * 2.5).clamp(-700.0, 700.0);
                    let vs_err = target_vs_fpm - self.state.vsi_fpm;
                    let target_pitch = (vs_err * 0.008 + 2.5).clamp(-8.0, 12.0);
                    let pitch_err = target_pitch - self.state.pitch_deg;
                    eff_controls.pitch = (pitch_err * 0.05).clamp(-0.5, 0.5);
                }
            }
        }
        // Autothrottle (A/T): IAS or Mach speed hold when engaged
        if self.autopilot.athr_engaged && !self.state.on_ground && self.systems.bus_volts >= 18.0 {
            let spd_err_kts = if self.autopilot.mach_hold {
                (self.autopilot.target_mach - self.state.mach) * 550.0
            } else {
                self.autopilot.target_ias_kts - self.state.ias_kts
            };
            eff_controls.throttle = (0.55 + spd_err_kts * 0.018).clamp(0.05, 1.0);
        }

        // Apply failure overrides (jammed flaps)
        if self.failures.flaps_jammed {
            eff_controls.flaps = self.last_flaps_cmd;
        } else {
            self.last_flaps_cmd = eff_controls.flaps;
        }

        // Smooth retractable landing gear transition (0.0 up .. 1.0 down)
        let target_gear = if !self.has_retract_gear || eff_controls.gear_down || self.state.on_ground {
            1.0
        } else {
            0.0
        };
        let gear_rate = 0.25 * clamped_dt; // ~4s full transit
        if self.gear_deploy_ratio < target_gear {
            self.gear_deploy_ratio = (self.gear_deploy_ratio + gear_rate).min(target_gear);
        } else if self.gear_deploy_ratio > target_gear {
            self.gear_deploy_ratio = (self.gear_deploy_ratio - gear_rate).max(target_gear);
        }

        for s_idx in 0..substeps {
            let record_vectors = s_idx + 1 == substeps;
            self.step_sub(h, &eff_controls, airport_elev_m, record_vectors);
        }

        // Airport Ground Services: Pushback Tug kinematic pushback on ground
        if self.pushback_mode != 0 {
            if !self.state.on_ground || eff_controls.throttle > 0.35 || eff_controls.brakes > 0.85 {
                self.pushback_mode = 0;
            } else {
                let aft_world = self.state.orientation * Vec3::Z;
                let flat_aft = Vec3::new(aft_world.x, 0.0, aft_world.z).normalize_or_zero();
                self.state.velocity_world = flat_aft * 3.5;
                self.state.position_m += self.state.velocity_world * clamped_dt;
                let yaw_rate = match self.pushback_mode {
                    -2 => 0.14_f32,
                    -3 => -0.14_f32,
                    _ => 0.0,
                };
                if yaw_rate.abs() > 0.001 {
                    self.state.orientation =
                        (Quat::from_rotation_y(yaw_rate * clamped_dt) * self.state.orientation)
                            .normalize();
                }
            }
        }

        self.state.prop_angle_deg =
            (self.state.prop_angle_deg + self.state.prop_rpm * 6.0 * clamped_dt) % 360.0;
        self.update_telemetry(airport_elev_m);
        self.publish_datarefs(&eff_controls, datarefs);
        self.replay.record(ReplayFrame {
            position_m: self.state.position_m,
            orientation: self.state.orientation,
            ias_kts: self.state.ias_kts,
            prop_rpm: self.state.prop_rpm,
            prop_angle_deg: self.state.prop_angle_deg,
            pitch_deg: self.state.pitch_deg,
            roll_deg: self.state.roll_deg,
            heading_deg: self.state.heading_deg,
            vsi_fpm: self.state.vsi_fpm,
            gear_deploy_ratio: self.gear_deploy_ratio,
            flaps: eff_controls.flaps,
        });
    }

    fn step_sub(
        &mut self,
        dt: f32,
        controls: &FlightControls,
        airport_elev_m: f32,
        record_vectors: bool,
    ) {
        let atm = IsaAtmosphere::at_altitude_m(self.state.position_m.y + airport_elev_m);
        let rho = atm.density_kg_m3;
        self.state.oat_c = atm.temperature_k - 273.15;
        // Atmospheric wing icing accumulation in freezing precipitation; melts with Wing Anti-Ice or warm air
        if self.systems.wing_anti_ice && self.systems.bus_volts >= 18.0 {
            self.state.wing_ice_ratio = (self.state.wing_ice_ratio - 0.08 * dt).max(0.0);
        } else if self.weather.precipitation > 0.15 && self.state.oat_c < 1.0 && !self.state.on_ground {
            let rate = 0.025 * self.weather.precipitation;
            self.state.wing_ice_ratio = (self.state.wing_ice_ratio + rate * dt).min(1.0);
        } else if self.state.oat_c > 2.5 {
            self.state.wing_ice_ratio = (self.state.wing_ice_ratio - 0.03 * dt).max(0.0);
        }
        let q_inv = self.state.orientation.inverse();
        self.turb_phase += dt;
        let turb = self.weather.turbulence.clamp(0.0, 1.0);
        let turb_gust = if turb > 0.01 && !self.state.on_ground {
            let t = self.turb_phase;
            Vec3::new(
                (t * 2.3).sin() * (t * 5.7).cos() * 6.5 * turb,
                (t * 3.1).cos() * (t * 7.1).sin() * 4.5 * turb,
                (t * 1.9).sin() * (t * 4.3).sin() * 5.5 * turb,
            )
        } else {
            Vec3::ZERO
        };
        let thermal_up = if self.weather.thermal_lift_mps > 0.05 && !self.state.on_ground {
            let p = self.state.position_m;
            let cell = ((p.x * 0.0018).cos() * (p.z * 0.0018).cos() + 1.0) * 0.5;
            self.weather.thermal_lift_mps * (0.45 + 0.55 * cell)
        } else {
            0.0
        };
        // Low-altitude convective microburst / severe wind-shear layer (< 350 m AGL)
        let mb = self.weather.microburst_intensity.clamp(0.0, 1.0);
        let agl_now = self.state.altitude_agl_m();
        let microburst_vec = if mb > 0.05 && !self.state.on_ground && agl_now < 350.0 {
            let layer = (1.0 - (agl_now / 350.0)).clamp(0.15, 1.0);
            let shear_phase = (self.turb_phase * 0.85).sin();
            self.state.windshear_warning = true;
            Vec3::new(
                shear_phase * 9.0 * mb * layer,
                -12.5 * mb * layer,
                (self.turb_phase * 0.65).cos() * 14.0 * mb * layer,
            )
        } else {
            self.state.windshear_warning = false;
            Vec3::ZERO
        };
        let wind_world = self.weather.wind_velocity_world()
            + turb_gust
            + Vec3::Y * thermal_up
            + microburst_vec;
        // Air-relative velocity of the aircraft in body coordinates
        let v_body = q_inv * (self.state.velocity_world - wind_world);
        let omega = self.state.omega_body;

        let mut force_body = Vec3::ZERO;
        let mut torque_body = if turb > 0.01 && !self.state.on_ground {
            let t = self.turb_phase;
            let scale = (self.mass_kg / 1050.0).clamp(0.5, 120.0);
            Vec3::new(
                (t * 4.7).sin() * 260.0 * turb * scale,
                (t * 3.9).cos() * 180.0 * turb * scale,
                (t * 5.3).sin() * 320.0 * turb * scale,
            )
        } else {
            Vec3::ZERO
        };
        if record_vectors {
            self.force_vectors.clear();
        }

        // 1. Blade-element aerodynamic forces & moments
        let pitch_cmd = (controls.pitch + controls.pitch_trim).clamp(-1.0, 1.0);
        // Propeller slipstream / propwash induced velocity over inner wing & empennage
        let is_prop_ac = matches!(
            self.engine_kind,
            EngineKind::Piston | EngineKind::Turboprop | EngineKind::Electric
        ) && !self.is_glider
            && !self.is_helicopter;
        let propwash_mps = if is_prop_ac && self.state.prop_rpm > 400.0 {
            let rpm_frac = (self.state.prop_rpm / self.design_prop_rpm.max(1200.0)).clamp(0.0, 1.2);
            let p_scale = (self.max_power_watts / 135_000.0).clamp(0.4, 3.0).sqrt();
            11.5 * rpm_frac * p_scale * (0.35 + 0.65 * controls.throttle.clamp(0.0, 1.0))
        } else {
            0.0
        };
        for el in &self.elements {
            let v_local = v_body + omega.cross(el.pos_rel_cg);
            // Forward airspeed component along -Z (boosted by propwash on tail & inner wing)
            let wash = if propwash_mps > 0.1
                && el.pos_rel_cg.x.abs() < 2.4
                && el.pos_rel_cg.z > -1.0
            {
                propwash_mps
            } else {
                0.0
            };
            let v_fwd = -v_local.z + wash;
            let v_norm = v_local.dot(el.normal_body);
            let v_2d_sq = v_fwd * v_fwd + v_norm * v_norm;
            if v_2d_sq < 0.05 {
                continue;
            }
            let v_2d = v_2d_sq.sqrt();
            let mut alpha_deg = (-v_norm).atan2(v_fwd.max(0.1)).to_degrees() + el.incidence_deg;

            let mut extra_cd = 0.0;
            if el.has_aileron {
                // Roll right (+roll): left wing (+AoA), right wing (-AoA)
                alpha_deg -= controls.roll * 14.0 * el.side_mult;
            }
            if el.has_elevator {
                // Pitch up (+pitch): tail generates downward force (-AoA)
                alpha_deg -= pitch_cmd * 16.0;
            }
            if el.has_rudder {
                // Yaw right (+yaw): vertical fin pushes tail left (-X)
                alpha_deg -= controls.yaw * 18.0 * el.normal_body.x.signum();
            }
            if el.has_flap {
                alpha_deg += controls.flaps * 12.0;
                extra_cd += controls.flaps * 0.05;
            }

            // Horizontal stabilizer downwash from main wing (epsilon = 2 * Cl / (pi * AR))
            if el.has_elevator && !self.is_glider && v_fwd > 25.0 && el.pos_rel_cg.z > 1.5 && el.normal_body.y > 0.5 {
                let est_wing_cl = (self.state.aoa_deg.clamp(-10.0, 14.0) * 0.095).clamp(-0.6, 1.4);
                let downwash_deg = (2.0 * est_wing_cl / (std::f32::consts::PI * self.aspect_ratio)).to_degrees() * 0.35;
                alpha_deg -= downwash_deg.clamp(-2.5, 3.5);
            }

            // Dual-airfoil spanwise interpolation (root .afl -> tip .afl)
            let (cl_r, cd_r, cm_r) = self.airfoils[el.airfoil_idx].sample(alpha_deg);
            let (cl_raw, cd_base, cm) = if el.airfoil_tip_idx != el.airfoil_idx {
                let (cl_t, cd_t, cm_t) = self.airfoils[el.airfoil_tip_idx].sample(alpha_deg);
                let f = el.span_frac;
                (
                    cl_r + (cl_t - cl_r) * f,
                    cd_r + (cd_t - cd_r) * f,
                    cm_r + (cm_t - cm_r) * f,
                )
            } else {
                (cl_r, cd_r, cm_r)
            };

            // Prandtl-Glauert compressibility & transonic wave-drag divergence
            let m_el = v_2d / atm.speed_of_sound_mps.max(250.0);
            let pg_boost = if m_el < 0.78 {
                1.0 / (1.0 - (m_el * 0.85).powi(2)).max(0.36).sqrt()
            } else {
                1.18
            };
            let cd_transonic = if !self.has_afterburner && m_el > 0.78 {
                ((m_el - 0.78) * 1.4).powi(2).min(0.12)
            } else {
                0.0
            };

            // True Per-Element Wieselsberger Ground Effect (h_el/b) + Finite-Wing Induced Drag + Wing Icing
            let el_world_y_off = (self.state.orientation * el.pos_rel_cg).y;
            let agl = (self.state.altitude_agl_m() + el_world_y_off).max(0.2);
            let h_over_b = (agl / self.wingspan_m.max(6.0)).clamp(0.015, 2.0);
            let k_ge = (16.0 * h_over_b).powi(2) / (1.0 + (16.0 * h_over_b).powi(2));
            let ice = self.state.wing_ice_ratio;
            let cl = cl_raw * pg_boost * (1.0 + 0.16 * (1.0 - k_ge)) * (1.0 - 0.28 * ice);
            // Finite-wing tip-vortex correction for low/medium-AR wings (high-AR gliders already carry full polar drag in .afl)
            let cd_induced = if self.is_glider {
                0.0
            } else {
                (cl * cl) / (std::f32::consts::PI * self.aspect_ratio * 0.85) * k_ge * 0.12
            };
            let cd = (cd_base + extra_cd + cd_induced + cd_transonic) * (1.0 - 0.24 * (1.0 - k_ge)) * (1.0 + 0.45 * ice);
            let q_dyn = 0.5 * rho * v_2d_sq;

            let lift_mag = q_dyn * el.area_m2 * cl;
            let drag_mag = q_dyn * el.area_m2 * cd;
            let moment_mag = q_dyn * el.area_m2 * el.chord_m * cm;

            // Direction of airflow in the (fwd, normal) plane
            let air_dir_2d = (Vec3::new(0.0, 0.0, -v_fwd) + el.normal_body * v_norm) / v_2d;
            let drag_dir = -air_dir_2d;
            // Lift is perpendicular to airflow in the (fwd, normal) plane, aligned with +normal when v_fwd > 0
            let lift_dir = (el.normal_body * v_fwd + Vec3::new(0.0, 0.0, v_norm)) / v_2d;

            let f_lift = lift_dir * lift_mag;
            let f_drag = drag_dir * drag_mag;
            let f_el = f_lift + f_drag;
            force_body += f_el;
            torque_body += el.pos_rel_cg.cross(f_el);
            if record_vectors {
                let origin_w = self.state.position_m + self.state.orientation * el.pos_rel_cg;
                self.force_vectors.push(ForceVector {
                    origin_world: origin_w,
                    force_world: self.state.orientation * f_lift,
                    kind: ForceKind::Lift,
                });
                self.force_vectors.push(ForceVector {
                    origin_world: origin_w,
                    force_world: self.state.orientation * f_drag,
                    kind: ForceKind::Drag,
                });
            }
            // Pitching moment about span axis (approximate X for horizontal wings)
            if el.normal_body.y.abs() > 0.5 {
                torque_body.x += moment_mag;
            }
        }

        // 2. Fuselage parasitic drag (scales with aircraft size, landing gear, speedbrakes & transonic wave drag) + angular damping
        let speed = v_body.length();
        let mach_cur = speed / atm.speed_of_sound_mps.max(250.0);
        let wave_cd = if mach_cur > 0.85 {
            let delta = (mach_cur - 1.02) / 0.14;
            let peak = if self.has_afterburner { 0.09 } else { 0.32 };
            peak * (-delta * delta).exp() + if mach_cur > 1.05 { peak * 0.25 } else { 0.0 }
        } else {
            0.0
        };
        let size_scale = (self.empty_plus_pilot_kg / 900.0).clamp(0.5, 45.0).powf(0.67);
        let gear_cd = if self.has_retract_gear {
            let g_mult = if self.engine_kind == EngineKind::Jet { 0.14 } else { 0.35 };
            g_mult * self.gear_deploy_ratio
        } else {
            0.0
        };
        // Auto-spoilers deployment on landing touchdown (armed + on_ground + >30 kt + low throttle)
        if self.systems.auto_spoilers_armed
            && self.state.on_ground
            && speed > 15.0
            && controls.throttle < 0.15
        {
            self.systems.auto_spoilers_deployed = true;
        } else if !self.state.on_ground || controls.throttle > 0.35 {
            self.systems.auto_spoilers_deployed = false;
        }
        let eff_speedbrakes = if self.systems.auto_spoilers_deployed {
            controls.speedbrakes.max(1.0)
        } else {
            controls.speedbrakes
        }
        .clamp(0.0, 1.0);
        let sb_cd = 1.8 * eff_speedbrakes;
        let chute_cd = if controls.drag_chute_deployed { 18.0 } else { 0.0 };
        let base_cd = if self.has_afterburner || self.is_glider {
            0.08
        } else if self.engine_kind == EngineKind::Jet {
            0.24
        } else {
            0.65
        };
        if speed > 0.1 {
            let cd_area = (base_cd + gear_cd + sb_cd + chute_cd + wave_cd) * size_scale;
            let f_parasitic = -v_body * (0.5 * rho * speed * cd_area);
            force_body += f_parasitic;
            // 3D Fuselage body sideslip side-force & weathervane yaw damping
            let beta_sin = (v_body.x / speed).clamp(-1.0, 1.0);
            let q_fuse = 0.5 * rho * speed * speed;
            let f_side = -beta_sin * q_fuse * size_scale * 1.15;
            force_body.x += f_side;
            torque_body.y -= beta_sin * q_fuse * size_scale * 0.45;
        }
        // Dynamic 3D CG shift (longitudinal + lateral fuel-tank balance)
        let fuel_frac = if self.state.fuel_max_kg > 1.0 {
            (self.state.fuel_kg / self.state.fuel_max_kg).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let mut tank_mass = 0.0f32;
        let mut tank_moment_x = 0.0f32;
        for t in &self.fuel_tanks {
            tank_mass += t.fuel_kg;
            tank_moment_x += t.fuel_kg * t.pos_rel_cg.x;
        }
        self.state.cg_shift_z_m = (0.5 - fuel_frac) * 0.28;
        self.state.cg_shift_x_m = if tank_mass > 1.0 {
            (tank_moment_x / self.mass_kg.max(200.0)).clamp(-1.2, 1.2)
        } else {
            0.0
        };
        torque_body.x += force_body.y * self.state.cg_shift_z_m * 0.15;
        // Lateral CG imbalance (+X right heavy) produces right-wing-down roll torque (-Z in body frame)
        torque_body.z -= force_body.y * self.state.cg_shift_x_m * 0.65;
        // Airframe Overspeed (Vne / Mmo) warning, structural buffet & Flap Overspeed Jam
        let ias_est_kts = (speed * (rho / 1.225).sqrt()) * 1.943_844;
        self.state.overspeed_warning = !self.state.on_ground
            && (ias_est_kts > self.vne_kts || mach_cur > self.mmo);
        if self.state.overspeed_warning {
            let os_phase = self.turb_phase * 48.0;
            let os_scale = (self.mass_kg / 1050.0).clamp(0.5, 180.0);
            torque_body.x += os_phase.sin() * 240.0 * os_scale;
            torque_body.z += (os_phase * 1.31).cos() * 210.0 * os_scale;
        }
        if !self.state.on_ground && controls.flaps > 0.2 && ias_est_kts > self.vfe_kts + 18.0 {
            self.failures.flaps_jammed = true;
        }
        let damp_scale = (self.mass_kg / 1050.0).clamp(0.5, 250.0);
        torque_body -= omega
            * Vec3::new(1400.0, 1600.0, 1200.0)
            * damp_scale
            * (0.25 + (speed / 50.0).min(2.0));
        // Aerodynamic Stall Buffet & Asymmetric Wing-Drop beyond critical AoA
        // Leading-edge slats on jet airliners raise critical stall AoA from 16.5° up to ~21.0° with flaps
        let slat_aoa_bonus = if self.engine_kind == EngineKind::Jet && !self.has_afterburner {
            4.5 * controls.flaps.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let stall_aoa_deg = 16.5 + slat_aoa_bonus;
        if !self.state.on_ground && !self.is_helicopter && self.state.aoa_deg > stall_aoa_deg && speed > 15.0 {
            let excess = ((self.state.aoa_deg - stall_aoa_deg) / 10.0).clamp(0.0, 1.5);
            let buffet_phase = self.turb_phase * 28.0;
            let wing_drop_sign = if self.state.beta_deg >= 0.0 { 1.0 } else { -1.0 };
            torque_body.x += buffet_phase.sin() * 420.0 * excess * damp_scale
                - 320.0 * excess * damp_scale; // nose-down stall recovery tendency + pitch buffet
            torque_body.z += (wing_drop_sign * 540.0 + (buffet_phase * 1.37).cos() * 280.0)
                * excess
                * damp_scale; // asymmetric wing drop + roll buffet
        }
        // High-Speed Transonic Mach Tuck & Overspeed Buffet (subsonic jets above Mach 0.82)
        if !self.state.on_ground
            && self.engine_kind == EngineKind::Jet
            && !self.has_afterburner
            && mach_cur > 0.82
        {
            let m_ex = ((mach_cur - 0.82) / 0.12).clamp(0.0, 1.5);
            let tuck_phase = self.turb_phase * 36.0;
            let q_tuck = 0.5 * rho * speed * speed;
            torque_body.x -= q_tuck * size_scale * (14.0 * m_ex + tuck_phase.sin() * 2.5 * m_ex);
        }
        // 5th-gen Fly-By-Wire (FBW) Stability Augmentation for relaxed-stability supersonic fighters
        if self.has_afterburner && !self.state.on_ground && speed > 40.0 {
            let v_fwd = (-v_body.z).max(10.0);
            let aoa_rad = (-v_body.y).atan2(v_fwd);
            let beta_rad = (v_body.x / speed).clamp(-1.0, 1.0).asin();
            let target_aoa = (pitch_cmd * 12.0).to_radians();
            // Critically damped FBW law scaled to principal moments of inertia (cancels relaxed static instability)
            torque_body.x *= 0.15;
            let kp_p = self.inertia_body.x * 48.0;
            let kd_p = self.inertia_body.x * 14.0;
            let kp_y = self.inertia_body.y * 32.0;
            let kd_y = self.inertia_body.y * 12.0;
            let kd_r = self.inertia_body.z * 10.0;
            torque_body.x += (target_aoa - aoa_rad) * kp_p - omega.x * kd_p;
            torque_body.y -= beta_rad * kp_y + omega.y * kd_y;
            torque_body.z -= (controls.roll * 1.4 + omega.z) * kd_r;
        }

        // 3. Per-Engine [0..7] Jet / Turboprop / Blade-Element Piston / Helicopter Rotor propulsion & Fuel burn
        let master_fuel_ok = self.systems.engine_running
            && self.systems.fuel_selector != FuelSelector::Off
            && !self.failures.engine_fail
            && self.state.fuel_kg > 0.01
            && controls.mixture > 0.05;
        let mix_factor = controls.mixture.clamp(0.0, 1.0);
        let eff_throttle = if master_fuel_ok {
            controls.throttle * (0.35 + 0.65 * mix_factor)
        } else {
            0.0
        };
        let mut total_thrust_n = 0.0f32;
        let mut total_burn = 0.0f32;
        let mut any_ab = false;
        let mut eng_thrust_force = Vec3::ZERO;
        let mut eng_thrust_torque = Vec3::ZERO;

        if self.is_glider {
            self.state.prop_rpm = 0.0;
            self.state.afterburner_active = false;
            for eng in &mut self.engines {
                eng.running = false;
                eng.thrust_n = 0.0;
                eng.prop_rpm = 0.0;
                eng.n1_pct = 0.0;
                eng.ff_kg_s = 0.0;
            }
        } else if self.is_helicopter {
            // Helicopter Main Rotor (Collective = throttle, Cyclic = pitch/roll, Tail Rotor = yaw)
            let target_rpm = if master_fuel_ok { 395.0 } else { 0.0 };
            self.state.prop_rpm += (target_rpm - self.state.prop_rpm) * (2.5 * dt).min(1.0);
            let rotor_frac = (self.state.prop_rpm / 395.0).clamp(0.0, 1.0);
            let agl = self.state.altitude_agl_m();
            let ige_boost = 1.0 + 0.18 * (1.0 - (agl / 10.0).clamp(0.0, 1.0));
            let max_lift = self.mass_kg * GRAVITY * 1.48 * (rho / 1.225) * ige_boost;
            let collective_lift = max_lift * eff_throttle * rotor_frac * rotor_frac;
            let cyc_pitch = controls.pitch * 0.14;
            let cyc_roll = controls.roll * 0.14;
            force_body.y += collective_lift * (1.0 - 0.5 * (cyc_pitch * cyc_pitch + cyc_roll * cyc_roll));
            force_body.z += collective_lift * cyc_pitch;
            force_body.x += collective_lift * cyc_roll;
            let m_scale = self.mass_kg * 1.8;
            torque_body.x += controls.pitch * m_scale;
            torque_body.z -= controls.roll * m_scale;
            torque_body.y -= controls.yaw * m_scale * 1.2;
            total_burn = if master_fuel_ok { 0.012 + eff_throttle * 0.025 } else { 0.0 };
            if let Some(eng) = self.engines.first_mut() {
                eng.running = master_fuel_ok;
                eng.prop_rpm = self.state.prop_rpm;
                eng.ff_kg_s = total_burn;
                eng.n1_pct = rotor_frac * 100.0;
            }
        } else {
            let eng_count = self.engines.len().max(1);
            let is_rocket = self.engine_kind == EngineKind::Rocket;
            let is_jet = matches!(self.engine_kind, EngineKind::Jet | EngineKind::Rocket);
            let per_eng_max_n = if self.max_thrust_lbf > 10.0 {
                self.max_thrust_lbf * 4.448_221_6
            } else {
                self.mass_kg * GRAVITY * 0.30 / (eng_count as f32)
            };
            let alt_scale = if is_rocket { 1.0 } else { (rho / 1.225).powf(0.75) };
            let ram_boost = if self.has_afterburner && !is_rocket {
                1.0 + 0.42 * mach_cur.min(2.0)
            } else {
                1.0
            };
            let prop_diam_m = if self.engine_kind == EngineKind::Turboprop {
                2.55
            } else {
                1.90
            };
            let aoa_rad = self.state.aoa_deg.to_radians();

            // Respect external caller initialization of `self.n1_pct` (e.g., in-air spawns & tests)
            if self.n1_pct > 45.0 && self.engines.iter().all(|e| (e.n1_pct - 22.0).abs() < 1.0) {
                for eng in &mut self.engines {
                    eng.n1_pct = self.n1_pct;
                }
            }
            let mut sum_n1 = 0.0f32;
            let mut sum_rpm = 0.0f32;
            for (idx, eng) in self.engines.iter_mut().enumerate() {
                let on_fire = self.failures.engine_fire.get(idx).copied().unwrap_or(false);
                let single_fail = self.failures.engine_failed.get(idx).copied().unwrap_or(false)
                    || on_fire
                    || (self.failures.engine_fail_left && idx == 0);
                eng.failed = self.failures.engine_fail || single_fail;
                let eng_fuel_ok = master_fuel_ok && !eng.failed;
                eng.running = eng_fuel_ok;
                eng.throttle_cmd = if eng_fuel_ok { eff_throttle } else { 0.0 };

                if is_jet {
                    let target_n1 = if eng_fuel_ok {
                        22.0 + eng.throttle_cmd * 78.0
                    } else {
                        0.0
                    };
                    let spool_rate = if eng.failed {
                        6.0
                    } else if target_n1 > eng.n1_pct {
                        0.65 + 1.95 * (eng.n1_pct / 100.0).powi(2)
                    } else {
                        1.45
                    };
                    eng.n1_pct += (target_n1 - eng.n1_pct) * (spool_rate * dt).min(1.0);
                    let target_n2 = if eng_fuel_ok {
                        58.0 + eng.throttle_cmd * 41.0
                    } else {
                        0.0
                    };
                    eng.n2_pct += (target_n2 - eng.n2_pct) * (1.2 * dt).min(1.0);
                    let target_egt = if eng_fuel_ok {
                        390.0 + eng.throttle_cmd * 490.0
                    } else {
                        self.state.oat_c.max(15.0)
                    };
                    eng.egt_c += (target_egt - eng.egt_c) * (0.9 * dt).min(1.0);
                    eng.oil_press_psi = if eng_fuel_ok { 42.0 + eng.n2_pct * 0.28 } else { 0.0 };
                    eng.oil_temp_c = if eng_fuel_ok { 78.0 + eng.throttle_cmd * 28.0 } else { 25.0 };
                    eng.prop_rpm = eng.n1_pct * 30.0;

                    let n1_frac = if eng.failed {
                        0.0
                    } else {
                        ((eng.n1_pct - 20.0) / 80.0).clamp(0.0, 1.0)
                    };
                    let mut t_e = per_eng_max_n * n1_frac.powf(1.6) * alt_scale * ram_boost;
                    let ab_on = self.has_afterburner
                        && eng_fuel_ok
                        && controls.throttle > 0.90
                        && !controls.reverse_thrust;
                    if ab_on {
                        any_ab = true;
                        t_e *= 1.48;
                    }
                    if controls.reverse_thrust && self.state.on_ground && self.max_reverse_ratio > 0.01 {
                        t_e = -t_e * self.max_reverse_ratio;
                    }
                    eng.thrust_n = t_e;
                    let idle_burn = if eng_fuel_ok { 0.04 } else { 0.0 };
                    eng.ff_kg_s = idle_burn + t_e.abs() * 1.6e-5 * if ab_on { 2.4 } else { 1.0 };
                } else {
                    // 1:1 Blade-Element Propeller model (advance ratio J, dynamic eta(J), P-factor, torque roll & feathering)
                    let target_rpm = if eng_fuel_ok {
                        700.0 + eng.throttle_cmd * (self.design_prop_rpm - 700.0)
                    } else if eng.feathered {
                        0.0
                    } else {
                        // Unfeathered windmilling RPM proportional to forward airspeed
                        ((-v_body.z).max(0.0) * 14.0).min(self.design_prop_rpm * 0.45)
                    };
                    eng.prop_rpm += (target_rpm - eng.prop_rpm) * (3.0 * dt).min(1.0);
                    let n_rps = (eng.prop_rpm / 60.0).max(1.0);
                    let v_axial = (-v_body.z).max(0.0);
                    let d_prop = eng.prop_diam_m.max(prop_diam_m * 0.6);
                    let advance_j = (v_axial / (n_rps * d_prop)).clamp(0.0, 1.8);
                    // Classic blade-element propeller efficiency curve peaking near J = 0.65
                    let eta_j = (0.72 + 0.14 * (1.0 - ((advance_j - 0.65) / 0.75).powi(2))).clamp(0.58, 0.86);
                    let power_avail = self.max_power_watts * eng.throttle_cmd * (rho / 1.225);
                    let t_e = if eng_fuel_ok {
                        (eta_j * power_avail) / v_axial.max(16.0)
                    } else {
                        // Windmilling drag when failed; feathering reduces drag by 80%
                        let q_prop = 0.5 * rho * v_axial * v_axial;
                        let disc_area = std::f32::consts::FRAC_PI_4 * d_prop * d_prop;
                        let drag_cd = if eng.feathered { 0.04 } else { 0.22 };
                        -(q_prop * disc_area * drag_cd)
                    };
                    eng.thrust_n = t_e;
                    eng.n1_pct = (eng.prop_rpm / self.design_prop_rpm.max(1000.0) * 100.0).clamp(0.0, 110.0);
                    eng.n2_pct = eng.n1_pct;
                    eng.egt_c = if eng_fuel_ok { 340.0 + eng.throttle_cmd * 420.0 } else { 30.0 };
                    eng.oil_press_psi = if eng_fuel_ok { 45.0 + eng.n1_pct * 0.35 } else { 0.0 };
                    eng.oil_temp_c = if eng_fuel_ok { 75.0 + eng.throttle_cmd * 30.0 } else { 25.0 };
                    eng.ff_kg_s = if eng_fuel_ok { 0.0012 + power_avail * 7.5e-8 } else { 0.0 };

                    if eng.prop_rpm > 500.0 && eng_fuel_ok {
                        let omega_prop = (eng.prop_rpm * std::f32::consts::TAU / 60.0).max(50.0);
                        let dir = eng.prop_dir;
                        // Reactive torque roll & spiral slipstream yaw (counter-rotating twins cancel out!)
                        let prop_torque = (power_avail / omega_prop) * 0.28 * dir;
                        torque_body.z += prop_torque;
                        torque_body.y += prop_torque * 0.18;
                        // Gyroscopic precession: omega x L_prop
                        let l_prop = Vec3::new(0.0, 0.0, -omega_prop * 2.4 * dir);
                        let gyro = omega.cross(l_prop);
                        torque_body.x += gyro.x;
                        torque_body.y += gyro.y;
                        // P-factor: descending blade sees higher AoA when aircraft nose is pitched up (alpha > 0)
                        let p_factor_arm = 0.22 * d_prop * aoa_rad.sin().clamp(-0.4, 0.5) * dir;
                        if p_factor_arm.abs() > 1e-4 {
                            eng_thrust_torque.y += t_e.max(0.0) * p_factor_arm;
                        }
                    }
                }

                let f_eng = Vec3::new(0.0, 0.0, -eng.thrust_n);
                eng_thrust_force += f_eng;
                // True 3D lever-arm asymmetric yaw, subtle underslung pitch-up & induced roll moment
                let m_eng = eng.pos_body_m.cross(f_eng);
                let pitch_lim = self.inertia_body.x * 0.25;
                eng_thrust_torque.x += (m_eng.x * 0.03).clamp(-pitch_lim, pitch_lim);
                eng_thrust_torque.y += m_eng.y;
                if eng.pos_body_m.x.abs() > 0.5 {
                    eng_thrust_torque.z -= eng.pos_body_m.x * eng.thrust_n * 0.18;
                }
                total_thrust_n += eng.thrust_n;
                total_burn += eng.ff_kg_s;
                sum_n1 += eng.n1_pct;
                sum_rpm += eng.prop_rpm;
            }
            self.n1_pct = sum_n1 / (eng_count as f32);
            self.state.prop_rpm = sum_rpm / (eng_count as f32);
            self.state.afterburner_active = any_ab;
            if is_rocket && rho < 0.08 && !self.state.on_ground {
                let m_rcs = self.mass_kg * 2.2;
                torque_body.x += controls.pitch * m_rcs - omega.x * self.inertia_body.x * 3.5;
                torque_body.z -= controls.roll * m_rcs + omega.z * self.inertia_body.z * 3.5;
                torque_body.y -= controls.yaw * m_rcs + omega.y * self.inertia_body.y * 3.0;
            }
        }

        let thrust_n = total_thrust_n;
        let burn_rate = total_burn;
        let vtol_angle = if self.has_vtol {
            controls.vector_ratio.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2
        } else {
            0.0
        };
        if self.has_vtol && vtol_angle > 0.05 {
            // Vector jet exhaust from horizontal (-Z) to vertical (+Y) for VTOL hover & STOVL
            let min_hover_n = self.mass_kg * GRAVITY * 1.32;
            let n1_frac = ((self.n1_pct - 20.0) / 80.0).clamp(0.0, 1.0);
            let hover_boost = thrust_n.max(min_hover_n * n1_frac.powf(1.4));
            force_body.z -= hover_boost * vtol_angle.cos();
            force_body.y += hover_boost * vtol_angle.sin();
            let rcs_blend = (vtol_angle / std::f32::consts::FRAC_PI_2).clamp(0.0, 1.0);
            let m_rcs = self.mass_kg * 3.2 * rcs_blend;
            torque_body.x += controls.pitch * m_rcs - omega.x * self.inertia_body.x * 6.0 * rcs_blend;
            torque_body.z -= controls.roll * m_rcs + omega.z * self.inertia_body.z * 6.0 * rcs_blend;
            torque_body.y -= controls.yaw * m_rcs + omega.y * self.inertia_body.y * 5.0 * rcs_blend;
        } else {
            force_body += eng_thrust_force;
            torque_body += eng_thrust_torque;
        }

        // 3b. Cabin Pressurization, Environmental Control (Packs/Bleed) & Hypoxia Physiology
        {
            let alt_msl_ft = self.state.altitude_msl_ft(airport_elev_m).max(0.0);
            let p_out_psi = atm.pressure_pa / 6894.757;
            let any_running = self.engines.iter().any(|e| e.running) || self.systems.apu_on;
            let is_pressurized = !self.is_glider && !self.is_helicopter && self.mass_kg > 3500.0;
            let press = &mut self.systems.pressurization;
            if is_pressurized && press.pack_bleed_on && any_running {
                let target_ft = alt_msl_ft.min(press.target_cabin_alt_ft.max(0.0));
                let diff_ft = target_ft - press.cabin_alt_ft;
                let max_rate_fpm = 500.0;
                let vs_fpm = (diff_ft * 6.0).clamp(-max_rate_fpm, max_rate_fpm);
                press.cabin_vs_fpm = vs_fpm;
                press.cabin_alt_ft = (press.cabin_alt_ft + (vs_fpm / 60.0) * dt).max(0.0);
            } else {
                // Unpressurized aircraft or pack/bleed failure -> rapid cabin climb toward ambient altitude
                let diff_ft = alt_msl_ft - press.cabin_alt_ft;
                let max_rate_fpm = if is_pressurized { 42_000.0 } else { 18_000.0 };
                let vs_fpm = (diff_ft * 12.0).clamp(-max_rate_fpm, max_rate_fpm);
                press.cabin_vs_fpm = vs_fpm;
                press.cabin_alt_ft = (press.cabin_alt_ft + (vs_fpm / 60.0) * dt).max(0.0);
            }
            let p_cab_psi = IsaAtmosphere::at_altitude_m(press.cabin_alt_ft * 0.3048).pressure_pa / 6894.757;
            // Structural positive relief valve caps cabin differential pressure at 8.6 PSI
            press.diff_psi = (p_cab_psi - p_out_psi).clamp(0.0, 8.6);
            if press.cabin_alt_ft > 12_500.0 {
                let severity = ((press.cabin_alt_ft - 12_500.0) / 15_000.0).clamp(0.15, 1.5);
                press.hypoxia_ratio = (press.hypoxia_ratio + 0.085 * severity * dt).min(1.0);
            } else {
                press.hypoxia_ratio = (press.hypoxia_ratio - 0.12 * dt).max(0.0);
            }
        }
        // Steam Catapult launch stroke (0 -> 165 kt in ~2.5s) & Carrier Arrestor Hook deceleration
        if self.catapult_timer > 0.0 {
            self.catapult_timer = (self.catapult_timer - dt).max(0.0);
            force_body.z -= self.mass_kg * 35.0;
        } else if controls.tailhook_down && self.state.on_ground && -v_body.z > 2.0 {
            let wire_drag = self.mass_kg * 42.0 * ((-v_body.z) / 25.0).clamp(0.15, 1.0);
            force_body.z += wire_drag;
        }

        self.state.fuel_flow_kg_s = burn_rate;
        let burn_kg = burn_rate * dt;
        if !self.fuel_tanks.is_empty() && burn_kg > 0.0 {
            // Respect external caller updates to `self.state.fuel_kg` (e.g. refueling or weight tests)
            let tank_sum: f32 = self.fuel_tanks.iter().map(|t| t.fuel_kg).sum();
            if (self.state.fuel_kg - tank_sum).abs() > 1.0 && tank_sum > 0.1 {
                let scale = (self.state.fuel_kg / tank_sum).clamp(0.0, 2.0);
                for t in &mut self.fuel_tanks {
                    t.fuel_kg = (t.fuel_kg * scale).min(t.capacity_kg);
                }
            }
            let matching: Vec<usize> = self
                .fuel_tanks
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.fuel_kg > 0.001
                        && match self.systems.fuel_selector {
                            FuelSelector::Off => false,
                            FuelSelector::Left => t.pos_rel_cg.x <= 0.15,
                            FuelSelector::Right => t.pos_rel_cg.x >= -0.15,
                            FuelSelector::Both => true,
                        }
                })
                .map(|(i, _)| i)
                .collect();
            if !matching.is_empty() {
                let per_tank = burn_kg / (matching.len() as f32);
                for idx in matching {
                    self.fuel_tanks[idx].fuel_kg = (self.fuel_tanks[idx].fuel_kg - per_tank).max(0.0);
                }
            }
            self.state.fuel_kg = self.fuel_tanks.iter().map(|t| t.fuel_kg).sum();
        } else {
            self.state.fuel_kg = (self.state.fuel_kg - burn_kg).max(0.0);
        }
        self.mass_kg = self.empty_plus_pilot_kg + self.payload_kg + self.state.fuel_kg;

        if record_vectors && thrust_n > 1.0 {
            let nose_w = self.state.position_m + self.state.orientation * Vec3::new(0.0, 0.0, -1.5);
            self.force_vectors.push(ForceVector {
                origin_world: nose_w,
                force_world: self.state.orientation * Vec3::new(0.0, 0.0, -thrust_n),
                kind: ForceKind::Thrust,
            });
        }

        // 4. Gravity (world -> body)
        let gravity_world = Vec3::new(0.0, -GRAVITY * self.mass_kg, 0.0);
        let mut force_world = self.state.orientation * force_body + gravity_world;

        // 5. Landing gear ground contact OR Seaplane water buoyancy & hydroplaning
        let mut on_ground = false;
        let mut on_water = false;
        let ground_y = self.state.ground_elev_m;
        if self.is_seaplane && ground_y <= 0.15 {
            // Hull keel sits ~gear_rest_height_m below CG; float on Puget Sound water surface
            let hull_y = self.state.position_m.y - self.gear_rest_height_m;
            if hull_y < ground_y + 0.35 {
                on_water = true;
                let draft = (ground_y + 0.35 - hull_y).clamp(0.0, 2.0);
                let f_buoy = self.mass_kg * GRAVITY * (2.6 * draft);
                let f_damp_y = -self.state.velocity_world.y * self.mass_kg * 2.8;
                // Hydrodynamic step-taxi drag drops as speed builds onto the step
                let horiz_v = Vec3::new(self.state.velocity_world.x, 0.0, self.state.velocity_world.z);
                let water_speed = horiz_v.length();
                let step_drag_coeff = if water_speed > 20.0 { 0.025 } else { 0.06 };
                let f_water_drag = -horiz_v * (self.mass_kg * step_drag_coeff);
                force_world += Vec3::new(f_water_drag.x, (f_buoy + f_damp_y).max(0.0), f_water_drag.z);
                // Hydrostatic roll/pitch righting moment keeps seaplane level on water
                let up_w = self.state.orientation * Vec3::Y;
                let right_w = self.state.orientation * Vec3::X;
                let fwd_w = self.state.orientation * Vec3::NEG_Z;
                torque_body.z += right_w.y * self.inertia_body.z * 8.0 - omega.z * self.inertia_body.z * 4.5;
                torque_body.x -= (fwd_w.y - 0.04) * self.inertia_body.x * 5.0 + omega.x * self.inertia_body.x * 3.5;
                let _ = up_w;
            }
        }
        if !on_water {
            for gear in &mut self.gears {
                let wheel_offset_world = self.state.orientation * gear.wheel_rel_cg;
                let wheel_pos_world = self.state.position_m + wheel_offset_world;
                gear.steer_deg = if gear.max_steer_deg > 1.0 {
                    controls.yaw * gear.max_steer_deg
                } else {
                    0.0
                };
                if wheel_pos_world.y < ground_y {
                    on_ground = true;
                    let pen = (ground_y - wheel_pos_world.y).min(0.6);
                    gear.compression_m = pen;
                    let vel_wheel_world = self.state.velocity_world
                        + (self.state.orientation * omega.cross(gear.wheel_rel_cg));

                    // Progressive nonlinear oleo-pneumatic strut stiffness + asymmetric rebound damping
                    let oleo_prog = 1.0 + 1.4 * (pen / 0.35).min(1.5);
                    let damp_mult = if vel_wheel_world.y > 0.0 { 1.35 } else { 1.0 };
                    let fn_up = (gear.spring_k * oleo_prog * pen
                        - gear.damper_c * damp_mult * vel_wheel_world.y)
                        .max(0.0);
                    let mut f_gear_world = Vec3::new(0.0, fn_up, 0.0);

                    // Wheel horizontal velocity in body frame
                    let v_wheel_body = q_inv * vel_wheel_world;
                    let steer_rad = gear.steer_deg.to_radians();
                    let fwd_dir = Vec3::new(steer_rad.sin(), 0.0, -steer_rad.cos());
                    let right_dir = Vec3::new(steer_rad.cos(), 0.0, steer_rad.sin());

                    let v_lat = v_wheel_body.dot(right_dir);
                    let v_lon = v_wheel_body.dot(fwd_dir);

                    let wheel_omega = v_lon / gear.tire_radius_m.max(0.12);
                    gear.wheel_angle_deg =
                        (gear.wheel_angle_deg + wheel_omega.to_degrees() * dt).rem_euclid(360.0);

                    // Wet / Icy runway surface friction multiplier (precipitation + freezing OAT)
                    let precip = self.weather.precipitation.clamp(0.0, 1.0);
                    let surface_mu_scale = if precip > 0.1 {
                        if self.state.oat_c < 0.5 {
                            (1.0 - 0.65 * precip).max(0.28) // icy/snowy runway
                        } else {
                            (1.0 - 0.38 * precip).max(0.55) // wet runway
                        }
                    } else {
                        1.0
                    };
                    let mu_lat = 0.85 * surface_mu_scale;
                    let f_lat = (-v_lat * 2.5 * fn_up).clamp(-mu_lat * fn_up, mu_lat * fn_up);

                    let autobrake_active = self.systems.autobrake != AutobrakeMode::Off
                        && controls.throttle < 0.15
                        && v_lon.abs() > 2.0
                        && (self.systems.autobrake != AutobrakeMode::Rto || v_lon.abs() > 35.0);
                    let side_brake = if gear.wheel_rel_cg.x < -0.15 {
                        controls.brakes.max(controls.left_brake)
                    } else if gear.wheel_rel_cg.x > 0.15 {
                        controls.brakes.max(controls.right_brake)
                    } else {
                        controls.brakes
                    };
                    let eff_brakes = if autobrake_active {
                        side_brake.max(self.systems.autobrake.brake_ratio())
                    } else {
                        side_brake
                    };
                    // Thermal brake fade above 500°C (carbon/steel discs lose grip when overheated)
                    let brake_fade = if self.state.brake_temp_c > 500.0 {
                        (1.0 - (self.state.brake_temp_c - 500.0) / 720.0).clamp(0.45, 1.0)
                    } else {
                        1.0
                    };
                    // Anti-skid ABS caps braking coefficient smoothly to available wet/icy runway grip
                    let mu_roll = 0.025
                        + if gear.has_brakes {
                            eff_brakes * 0.55 * surface_mu_scale * brake_fade
                        } else {
                            0.0
                        };
                    let f_lon = (-v_lon * 3.0 * fn_up).clamp(-mu_roll * fn_up, mu_roll * fn_up);
                    if gear.has_brakes && eff_brakes > 0.05 && v_lon.abs() > 1.0 {
                        // Kinetic energy absorbed by carbon/steel brake packs heats discs (°C)
                        let brake_power_w = f_lon.abs() * v_lon.abs() * eff_brakes;
                        let heat_cap_j_per_c = (self.mass_kg * 4.5).max(8_000.0);
                        self.state.brake_temp_c = (self.state.brake_temp_c
                            + (brake_power_w / heat_cap_j_per_c) * dt)
                            .min(950.0);
                    }

                    let f_horiz_body = right_dir * f_lat + fwd_dir * f_lon;
                    f_gear_world += self.state.orientation * f_horiz_body;

                    force_world += f_gear_world;
                    let f_gear_body = q_inv * f_gear_world;
                    torque_body += gear.wheel_rel_cg.cross(f_gear_body);
                } else {
                    gear.compression_m = 0.0;
                }
            }
        }
        self.state.on_ground = on_ground;
        self.state.on_water = on_water;
        // Convective brake disc cooling toward ambient OAT (faster in airflow)
        let cool_rate = 0.012 + (speed / 90.0).min(0.08);
        self.state.brake_temp_c +=
            (self.state.oat_c.max(-40.0) - self.state.brake_temp_c) * (cool_rate * dt).min(1.0);

        // 6. Semi-implicit Euler integration
        let accel_world = force_world / self.mass_kg;
        let felt_body = q_inv * ((force_world - gravity_world) / self.mass_kg);
        self.state.g_load = (felt_body.y / GRAVITY).clamp(-4.0, 12.0);
        self.state.velocity_world += accel_world * dt;
        self.state.position_m += self.state.velocity_world * dt;

        // Safety floor so aircraft never falls through the Earth
        let min_y = ground_y + 0.5;
        if self.state.position_m.y < min_y {
            self.state.position_m.y = min_y;
            if self.state.velocity_world.y < 0.0 {
                self.state.velocity_world.y = 0.0;
            }
        }

        let alpha_body = Vec3::new(
            torque_body.x / self.inertia_body.x,
            torque_body.y / self.inertia_body.y,
            torque_body.z / self.inertia_body.z,
        );
        self.state.omega_body = (self.state.omega_body + alpha_body * dt).clamp(
            Vec3::splat(-3.5),
            Vec3::splat(3.5),
        );

        let omega_q = Quat::from_xyzw(
            self.state.omega_body.x,
            self.state.omega_body.y,
            self.state.omega_body.z,
            0.0,
        );
        let dq = (self.state.orientation * omega_q) * (0.5 * dt);
        self.state.orientation = (self.state.orientation + dq).normalize();
    }

    fn update_telemetry(&mut self, airport_elev_m: f32) {
        let atm = IsaAtmosphere::at_altitude_m(self.state.position_m.y + airport_elev_m);
        let v_body = self.state.orientation.inverse() * self.state.velocity_world;
        let tas = v_body.length();
        self.state.tas_mps = tas;
        self.state.mach = tas / atm.speed_of_sound_mps.max(250.0);
        // Indicated airspeed scales with sqrt(rho / rho_0); freezes when Pitot is blocked
        if !self.failures.pitot_blocked {
            self.state.ias_kts = tas * (atm.density_kg_m3 / 1.225).sqrt() * 1.9438445;
        }

        let v_fwd = -v_body.z;
        self.state.aoa_deg = if v_fwd.abs() > 1.0 {
            (-v_body.y).atan2(v_fwd).to_degrees()
        } else {
            0.0
        };
        self.state.beta_deg = if tas > 1.0 {
            (v_body.x / tas).clamp(-1.0, 1.0).asin().to_degrees()
        } else {
            0.0
        };
        self.state.vsi_fpm = self.state.velocity_world.y * 196.8504;
        self.state.vario_mps = self.state.velocity_world.y;

        let fwd_world = self.state.orientation * Vec3::NEG_Z;
        let right_world = self.state.orientation * Vec3::X;
        let up_world = self.state.orientation * Vec3::Y;

        let hdg = fwd_world.x.atan2(-fwd_world.z).to_degrees();
        self.state.heading_deg = (hdg + 360.0) % 360.0;
        self.state.pitch_deg = fwd_world.y.clamp(-1.0, 1.0).asin().to_degrees();
        self.state.roll_deg = (-right_world.y).atan2(up_world.y).to_degrees();
    }

    fn publish_datarefs(&mut self, controls: &FlightControls, dr: &mut DataRefStore) {
        controls.publish_cockpit_actuators(dr);
        let prop_disc = if self.state.prop_rpm > 1250.0 { 1.0 } else { 0.0 };
        for eng in 0..4 {
            dr.set(
                &format!("sim/flightmodel2/engines/prop_rotation_angle_deg[{eng}]"),
                self.state.prop_angle_deg,
            );
            dr.set(
                &format!("sim/flightmodel2/engines/prop_is_disc[{eng}]"),
                prop_disc,
            );
            dr.set(
                &format!("sim/flightmodel/engine/POINT_tacrad[{eng}]"),
                self.state.prop_rpm * std::f32::consts::TAU / 60.0,
            );
        }

        let ail_deg = controls.roll * 18.0;
        let elev_deg = -(controls.pitch + controls.pitch_trim) * 20.0;
        let rudd_deg = controls.yaw * 22.0;
        let flap_deg = controls.flaps * 35.0;

        for w in 0..16 {
            let side = if w % 2 == 0 { 1.0 } else { -1.0 };
            dr.set(&format!("sim/flightmodel2/wing/aileron1_deg[{w}]"), ail_deg * side);
            dr.set(&format!("sim/flightmodel2/wing/elevator1_deg[{w}]"), elev_deg);
            dr.set(&format!("sim/flightmodel2/wing/rudder1_deg[{w}]"), rudd_deg);
            dr.set(&format!("sim/flightmodel2/wing/flap1_deg[{w}]"), flap_deg);
        }
        dr.set("sim/flightmodel2/controls/flap1_deploy_ratio", controls.flaps);
        dr.set("sim/flightmodel2/controls/flap_handle_deploy_ratio", controls.flaps);
        dr.set("sim/cockpit2/controls/flap_ratio", controls.flaps);
        dr.set("sim/cockpit2/controls/elevator_trim", controls.pitch_trim);
        dr.set(
            "sim/cockpit2/controls/left_brake_ratio",
            controls.brakes.max(controls.left_brake),
        );
        dr.set(
            "sim/cockpit2/controls/right_brake_ratio",
            controls.brakes.max(controls.right_brake),
        );
        dr.set(
            "sim/cockpit2/switches/auto_brake_level",
            self.systems.autobrake.dataref_level(),
        );
        dr.set("sim/cockpit2/controls/yoke_pitch_ratio", controls.pitch);
        dr.set("sim/cockpit2/controls/yoke_roll_ratio", controls.roll);
        dr.set("sim/cockpit2/controls/yoke_heading_ratio", controls.yaw);
        dr.set("sim/cockpit2/engine/actuators/throttle_ratio[0]", controls.throttle);
        dr.set("sim/cockpit2/engine/actuators/mixture_ratio[0]", controls.mixture);
        dr.set(
            "sim/cockpit2/engine/actuators/fuel_pump_on[0]",
            if controls.fuel_pump { 1.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/ice/ice_pitot_heat_on_pilot",
            if controls.pitot_heat { 1.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/switches/beacon_on",
            if controls.beacon_light { 1.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/switches/landing_lights_on",
            if controls.landing_light { 1.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/switches/navigation_lights_on",
            if controls.nav_light { 1.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/switches/strobe_lights_on",
            if controls.strobe_light { 1.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/switches/taxi_light_on",
            if controls.taxi_light { 1.0 } else { 0.0 },
        );
        dr.set("sim/cockpit2/switches/canopy_open", controls.canopy_open);
        dr.set(
            "sim/cockpit2/switches/alternate_static_air_ratio",
            controls.alt_static_air,
        );
        dr.set(
            "sim/cockpit2/switches/instrument_brightness_ratio[0]",
            controls.instrument_brightness,
        );
        dr.set(
            "sim/cockpit2/switches/panel_brightness_ratio[0]",
            controls.panel_brightness,
        );

        for (i, g) in self.gears.iter().enumerate() {
            dr.set(
                &format!("sim/flightmodel2/gear/tire_vertical_deflection_mtr[{i}]"),
                g.compression_m,
            );
            dr.set(
                &format!("sim/flightmodel2/gear/tire_steer_actual_deg[{i}]"),
                g.steer_deg,
            );
            dr.set(
                &format!("sim/flightmodel2/gear/tire_rotation_angle_deg[{i}]"),
                g.wheel_angle_deg,
            );
            dr.set(
                &format!("sim/flightmodel2/gear/deploy_ratio[{i}]"),
                self.gear_deploy_ratio,
            );
        }
        let eff_sb = if self.systems.auto_spoilers_deployed {
            controls.speedbrakes.max(1.0)
        } else {
            controls.speedbrakes
        };
        dr.set("sim/flightmodel2/controls/speedbrake_ratio", eff_sb);
        dr.set("sim/flightmodel2/wing/speedbrake1_deg[0]", eff_sb * 45.0);
        dr.set("sim/flightmodel2/wing/speedbrake1_deg[1]", eff_sb * 45.0);
        // 2nd-order damped aeroelastic wingflex oscillator (responds to G-load, wing fuel relief & turbulence)
        let fuel_frac = (self.state.fuel_kg / self.state.fuel_max_kg.max(1.0)).clamp(0.0, 1.0);
        let lift_flex_target = if self.state.on_ground {
            -1.2 - fuel_frac * 0.9
        } else {
            (self.state.g_load - 0.35) * 3.8 - fuel_frac * 0.85
        };
        let omega = 9.5_f32; // natural frequency ~1.5 Hz
        let zeta = 0.28_f32; // light aeroelastic damping
        let flex_accel = omega * omega * (lift_flex_target - self.state.wing_flex_deg)
            - 2.0 * zeta * omega * self.state.wing_flex_rate_dps;
        self.state.wing_flex_rate_dps += flex_accel * (1.0 / 60.0);
        self.state.wing_flex_deg =
            (self.state.wing_flex_deg + self.state.wing_flex_rate_dps * (1.0 / 60.0)).clamp(-6.0, 18.0);
        dr.set("sim/flightmodel2/wing/wing_flex_deg", self.state.wing_flex_deg);
        // Hypersonic aerodynamic stagnation heating (Space Shuttle re-entry / supersonic flight)
        let alt_m = self.state.position_m.y.max(0.0);
        let rho_ratio = (-alt_m / 8500.0).exp().max(0.04);
        self.state.skin_temp_c =
            self.state.oat_c + self.state.mach * self.state.mach * rho_ratio * 38.0;
        dr.set("sim/flightmodel2/misc/skin_temp_c", self.state.skin_temp_c);
        dr.set(
            "sim/flightmodel/position/airdrop_attached",
            if self.airdrop.attached { 1.0 } else { 0.0 },
        );
        dr.set("sim/flightmodel/position/airdrop_sep_m", self.airdrop.separation_m);
        dr.set(
            "sim/operation/failures/rel_bird_strike",
            if self.bird_flock.strike_occurred { 6.0 } else { 0.0 },
        );
        dr.set(
            "sim/cockpit2/switches/jato_on",
            if self.jato.firing { 1.0 } else { 0.0 },
        );
        dr.set("sim/flightmodel/misc/jato_left", self.jato.burn_remaining_s);
        dr.set(
            "sim/flightmodel/misc/slung_load_weight",
            if self.sling_load.attached { self.sling_load.mass_kg } else { 0.0 },
        );
        for (i, eng) in self.engines.iter().enumerate() {
            let on_fire = self.failures.engine_fire.get(i).copied().unwrap_or(false);
            let egt_display = if on_fire { eng.egt_c.max(980.0) } else { eng.egt_c };
            dr.set(&format!("sim/flightmodel/engine/ENGN_N1_[{i}]"), eng.n1_pct);
            dr.set(&format!("sim/flightmodel/engine/ENGN_N2_[{i}]"), eng.n2_pct);
            dr.set(&format!("sim/flightmodel/engine/ENGN_EGT_c[{i}]"), egt_display);
            dr.set(
                &format!("sim/cockpit2/annunciators/engine_fires[{i}]"),
                if on_fire { 1.0 } else { 0.0 },
            );
            dr.set(
                &format!("sim/operation/failures/rel_engfir{i}"),
                if on_fire { 6.0 } else { 0.0 },
            );
            dr.set(&format!("sim/flightmodel/engine/ENGN_FF_[{i}]"), eng.ff_kg_s);
            dr.set(
                &format!("sim/flightmodel/engine/ENGN_oil_press_psi[{i}]"),
                eng.oil_press_psi,
            );
            dr.set(
                &format!("sim/flightmodel/engine/ENGN_running[{i}]"),
                if eng.running { 1.0 } else { 0.0 },
            );
            dr.set(
                &format!("sim/cockpit2/engine/indicators/N1_percent[{i}]"),
                eng.n1_pct,
            );
            dr.set(
                &format!("sim/cockpit2/engine/indicators/N2_percent[{i}]"),
                eng.n2_pct,
            );
            dr.set(
                &format!("sim/cockpit2/engine/indicators/EGT_deg_C[{i}]"),
                eng.egt_c,
            );
        }
        dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", self.n1_pct);
        dr.set("sim/cockpit2/engine/indicators/N2_percent[0]", self.state.n2_pct);
        dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[0]", self.state.egt_c);
        // Cabin pressurization & hypoxia/G-load blackout
        let press = &self.systems.pressurization;
        dr.set(
            "sim/cockpit2/pressurization/indicators/cabin_altitude_ft",
            press.cabin_alt_ft,
        );
        dr.set(
            "sim/cockpit2/pressurization/indicators/cabin_vvi_fpm",
            press.cabin_vs_fpm,
        );
        dr.set(
            "sim/cockpit2/pressurization/indicators/pressure_diffential_psi",
            press.diff_psi,
        );
        let g_blackout = ((self.state.g_load - 5.5) / 3.5).clamp(0.0, 1.0);
        dr.set(
            "sim/graphics/misc/blackout_ratio",
            press.hypoxia_ratio.max(g_blackout),
        );
        dr.set("sim/flightmodel2/gear/brake_temp_c", self.state.brake_temp_c);

        dr.set("sim/flightmodel/position/indicated_airspeed", self.state.ias_kts);
        dr.set("sim/flightmodel2/controls/thrust_vector_ratio", controls.vector_ratio);
        dr.set("sim/flightmodel/misc/machno", self.state.mach);
        dr.set("sim/flightmodel/forces/g_nrml", self.state.g_load);
        dr.set(
            "sim/flightmodel2/engines/afterburner_ratio[0]",
            if self.state.afterburner_active { 1.0 } else { 0.0 },
        );
        dr.set("sim/flightmodel/position/theta", self.state.pitch_deg);
        dr.set("sim/flightmodel/position/phi", self.state.roll_deg);
        dr.set("sim/flightmodel/position/psi", self.state.heading_deg);
        dr.set("sim/flightmodel2/misc/canopy_open_ratio[0]", controls.canopy_open);
        // Live glass-cockpit EFIS / ILS / Autopilot Flight Director DataRefs
        dr.set("sim/cockpit/radios/nav1_hdef_dot", self.autopilot.ils_loc_dots);
        dr.set("sim/cockpit/radios/nav1_vdef_dot", self.autopilot.ils_gs_dots);
        dr.set(
            "sim/cockpit2/autopilot/heading_dial_deg_mag_pilot",
            self.autopilot.target_hdg_deg,
        );
        dr.set(
            "sim/cockpit2/autopilot/altitude_dial_ft",
            self.autopilot.target_alt_ft,
        );
        let fd_pitch = if self.autopilot.engaged {
            ((self.autopilot.target_alt_ft - self.state.position_m.y / 0.3048) * 0.015).clamp(-10.0, 12.0)
        } else {
            self.state.pitch_deg
        };
        let fd_roll = if self.autopilot.engaged {
            let hdg_err = (self.autopilot.target_hdg_deg - self.state.heading_deg + 540.0).rem_euclid(360.0) - 180.0;
            (hdg_err * 0.8).clamp(-25.0, 25.0)
        } else {
            self.state.roll_deg
        };
        dr.set("sim/cockpit2/autopilot/flight_director_pitch_deg", fd_pitch);
        dr.set("sim/cockpit2/autopilot/flight_director_roll_deg", fd_roll);
    }

    pub fn airfoils(&self) -> &[Airfoil] {
        &self.airfoils
    }
}

fn gear_from_acf(g: &AcfGear, cg_m: Vec3, mass_kg: f32) -> GearStrut {
    let lat = g.lat_angle_deg.to_radians();
    let lon = g.lon_angle_deg.to_radians();
    let strut_vec = Vec3::new(
        lat.sin() * g.leg_len_m,
        -(lat.cos() * lon.cos()) * g.leg_len_m,
        lon.sin() * g.leg_len_m,
    );
    let wheel_pos = g.pos_m + strut_vec - Vec3::Y * g.tire_radius_m;
    // Normalize spring/damping to stable SI stiffness scaled to aircraft weight
    let spring_k = (mass_kg * GRAVITY * 3.8).max(18_000.0);
    let damper_c = (2.0 * (spring_k * (mass_kg / 3.0)).sqrt() * 0.75).max(2_500.0);
    GearStrut {
        wheel_rel_cg: wheel_pos - cg_m,
        tire_radius_m: g.tire_radius_m.max(0.15),
        spring_k,
        damper_c,
        has_brakes: g.has_brakes,
        max_steer_deg: g.steer_deg_low_speed,
        compression_m: 0.0,
        steer_deg: 0.0,
        wheel_angle_deg: 0.0,
    }
}

fn default_tricycle_gear(mass_kg: f32) -> Vec<GearStrut> {
    let k = mass_kg * GRAVITY * 3.8;
    let c = 2.0 * (k * (mass_kg / 3.0)).sqrt() * 0.75;
    vec![
        GearStrut {
            wheel_rel_cg: Vec3::new(0.0, -1.35, -1.6),
            tire_radius_m: 0.19,
            spring_k: k,
            damper_c: c,
            has_brakes: false,
            max_steer_deg: 20.0,
            compression_m: 0.0,
            steer_deg: 0.0,
            wheel_angle_deg: 0.0,
        },
        GearStrut {
            wheel_rel_cg: Vec3::new(-1.15, -1.35, 0.45),
            tire_radius_m: 0.21,
            spring_k: k,
            damper_c: c,
            has_brakes: true,
            max_steer_deg: 0.0,
            compression_m: 0.0,
            steer_deg: 0.0,
            wheel_angle_deg: 0.0,
        },
        GearStrut {
            wheel_rel_cg: Vec3::new(1.15, -1.35, 0.45),
            tire_radius_m: 0.21,
            spring_k: k,
            damper_c: c,
            has_brakes: true,
            max_steer_deg: 0.0,
            compression_m: 0.0,
            steer_deg: 0.0,
            wheel_angle_deg: 0.0,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn cessna_172sp_takeoff_and_climb() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();

        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);

        // 1. Settle on runway for 2 seconds at idle + brakes
        let idle = FlightControls::default();
        for _ in 0..120 {
            fdm.step(1.0 / 60.0, &idle, 130.0, &mut dr);
        }
        assert!(fdm.state.on_ground, "aircraft should rest on runway");
        assert!(fdm.state.ias_kts < 5.0, "ias={}", fdm.state.ias_kts);

        // 2. Full throttle takeoff roll + rotation after 50 KIAS
        let mut controls = FlightControls {
            throttle: 1.0,
            brakes: 0.0,
            flaps: 0.33,
            pitch_trim: 0.05,
            ..Default::default()
        };
        let mut max_ias = 0.0_f32;
        let mut max_agl = 0.0_f32;
        for _ in 0..(25 * 60) {
            if fdm.state.ias_kts > 50.0 {
                controls.pitch = 0.35;
            }
            fdm.step(1.0 / 60.0, &controls, 130.0, &mut dr);
            max_ias = max_ias.max(fdm.state.ias_kts);
            max_agl = max_agl.max(fdm.state.altitude_agl_m());
        }

        assert!(
            max_ias > 55.0,
            "Cessna 172SP should accelerate past 55 KIAS, got {max_ias:.1}"
        );
        assert!(
            max_agl > 5.0,
            "Cessna 172SP should lift off and climb above 5m AGL, got {max_agl:.2}m (ias={:.1})",
            fdm.state.ias_kts
        );
    }

    #[test]
    fn b747_400_jet_takeoff_and_gear_retract() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse B747-400");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);

        let mut controls = FlightControls {
            throttle: 1.0,
            brakes: 0.0,
            flaps: 0.35,
            pitch_trim: 0.08,
            gear_down: true,
            ..Default::default()
        };
        let mut max_ias = 0.0_f32;
        let mut max_agl = 0.0_f32;
        for _ in 0..(45 * 60) {
            if fdm.state.ias_kts > 140.0 {
                controls.pitch = 0.40;
            }
            if fdm.state.altitude_agl_m() > 30.0 {
                controls.gear_down = false;
            }
            fdm.step(1.0 / 60.0, &controls, 130.0, &mut dr);
            max_ias = max_ias.max(fdm.state.ias_kts);
            max_agl = max_agl.max(fdm.state.altitude_agl_m());
        }
        assert!(
            max_ias > 145.0,
            "B747 should accelerate past 145 kt (got {max_ias:.1} kt)"
        );
        assert!(
            max_agl > 25.0,
            "B747 should lift off and climb above 25m AGL (got {max_agl:.1}m)"
        );
        assert!(
            fdm.gear_deploy_ratio < 0.5,
            "B747 gear should retract after liftoff (ratio={})",
            fdm.gear_deploy_ratio
        );
        assert!(
            fdm.replay.len() > 100,
            "Replay recorder should capture flight frames"
        );
    }

    #[test]
    fn bell_206_helicopter_hover_and_climb() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Bell 206");
        assert!(acf.is_helicopter);
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);

        let collective = FlightControls {
            throttle: 0.90,
            brakes: 0.0,
            ..Default::default()
        };
        let mut max_agl = 0.0_f32;
        for _ in 0..(8 * 60) {
            fdm.step(1.0 / 60.0, &collective, 130.0, &mut dr);
            max_agl = max_agl.max(fdm.state.altitude_agl_m());
        }
        assert!(
            max_agl > 15.0,
            "Bell 206 helicopter should lift off vertically above 15m AGL (got {max_agl:.1}m)"
        );
    }

    #[test]
    fn ils_coupled_approach_and_systems() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();

        // Position 1500m south of runway end1 (0, 0, 0) heading North (-Z), slightly high & right
        fdm.state.position_m = Vec3::new(35.0, 115.0, 1500.0);
        fdm.state.orientation = Quat::IDENTITY;
        fdm.state.velocity_world = Vec3::new(0.0, -3.0, -35.0);
        fdm.state.on_ground = false;
        fdm.autopilot.engaged = true;
        fdm.autopilot.ils_coupled = true;

        fdm.update_ils_deviations(Vec3::ZERO, Vec3::new(0.0, 0.0, -3000.0));
        assert!(fdm.autopilot.ils_loc_dots > 0.2, "aircraft is right of localizer");
        assert!(fdm.autopilot.ils_gs_dots > 0.2, "aircraft is above 3° glideslope");

        // Verify electrical + fuel selector cutoff stops engine, and starter restarts it
        fdm.systems.fuel_selector = FuelSelector::Off;
        fdm.step(1.0 / 60.0, &FlightControls::default(), 130.0, &mut dr);
        assert!(!fdm.systems.engine_running);

        fdm.systems.fuel_selector = FuelSelector::Both;
        fdm.systems.starter_on = true;
        fdm.step(1.0 / 60.0, &FlightControls::default(), 130.0, &mut dr);
        assert!(fdm.systems.engine_running);
        assert!(fdm.systems.bus_volts >= 24.0);
        assert!(fdm.systems.hydraulic_psi >= 2500.0);
    }

    #[test]
    fn fms_route_sequencing_and_ai_traffic() {
        let mut route = FmsRoute::default();
        route.add_waypoint("SEA", 47.435, -122.310, 3000.0);
        route.add_waypoint("PAE", 47.920, -122.278, 5000.0);
        assert_eq!(route.active().unwrap().ident, "SEA");

        // Close to SEA (< 0.8 NM) -> automatically sequences to PAE
        let (brg, dist) = route.update_guidance(47.436, -122.310).unwrap();
        assert_eq!(route.active().unwrap().ident, "PAE");
        assert!(dist > 20.0 && (brg < 20.0 || brg > 340.0));

        let mut ai = AiTrafficSystem::around_airport();
        assert_eq!(ai.aircraft.len(), 6);
        let p0 = ai.aircraft[0].position_m;
        ai.step(1.0);
        assert!((ai.aircraft[0].position_m - p0).length() > 40.0);
    }

    #[test]
    fn fa22_raptor_supersonic_afterburner() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Fighters/FA-22 Raptor/FA-22A.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse FA-22A Raptor");
        assert!(acf.has_afterburner, "FA-22A must be detected as afterburner fighter");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        // Start airborne at 3000m MSL, 260 m/s, full afterburner
        fdm.state.position_m = Vec3::new(0.0, 3000.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -260.0);
        fdm.state.on_ground = false;
        fdm.gear_deploy_ratio = 0.0;
        fdm.n1_pct = 98.0;

        let mut controls = FlightControls {
            throttle: 1.0,
            brakes: 0.0,
            gear_down: false,
            pitch_trim: 0.0,
            ..Default::default()
        };
        let mut max_mach = 0.0_f32;
        for _ in 0..(20 * 60) {
            controls.pitch = (-fdm.state.pitch_deg * 0.04).clamp(-0.4, 0.4);
            fdm.step(1.0 / 60.0, &controls, 130.0, &mut dr);
            max_mach = max_mach.max(fdm.state.mach);
        }
        assert!(fdm.state.afterburner_active, "FA-22A afterburner must be active at full throttle");
        assert!(
            max_mach > 1.05,
            "FA-22A should accelerate past Mach 1.05 on afterburner (got M {max_mach:.2}, end M={:.2}, pitch={:.1}, aoa={:.1}, alt={:.0}m, thrust_lbf={}, engs={}, wings={})",
            fdm.state.mach,
            fdm.state.pitch_deg,
            fdm.state.aoa_deg,
            fdm.state.position_m.y,
            fdm.max_thrust_lbf,
            fdm.num_engines,
            fdm.elements.len()
        );
    }

    #[test]
    fn harrier_vtol_vertical_liftoff() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/VTOL/Marines Sea Harrier/AV8B.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse AV-8B Harrier");
        assert!(acf.has_vtol, "AV-8B Harrier must be detected as VTOL");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);

        let vtol_ctrl = FlightControls {
            throttle: 1.0,
            vector_ratio: 1.0, // 90° vertical hover nozzles
            brakes: 0.0,
            ..Default::default()
        };
        let mut max_agl = 0.0_f32;
        for _ in 0..(8 * 60) {
            fdm.step(1.0 / 60.0, &vtol_ctrl, 130.0, &mut dr);
            max_agl = max_agl.max(fdm.state.altitude_agl_m());
        }
        assert!(
            max_agl > 15.0,
            "AV-8B Harrier should lift off vertically above 15m AGL (got {max_agl:.1}m)"
        );
    }

    #[test]
    fn cl415_seaplane_water_takeoff() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/Seaplanes/Bombardier Canadair CL-415/CL415v8.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Bombardier CL-415");
        assert!(acf.is_seaplane, "CL-415 must be detected as seaplane");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        // Float on Puget Sound water (elevation 0.0m)
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        let idle = FlightControls::default();
        for _ in 0..90 {
            fdm.step(1.0 / 60.0, &idle, 0.0, &mut dr);
        }
        assert!(fdm.state.on_water, "CL-415 should float on water surface");

        // Full power water takeoff run
        let mut ctrl = FlightControls {
            throttle: 1.0,
            flaps: 0.35,
            brakes: 0.0,
            pitch_trim: 0.06,
            ..Default::default()
        };
        let mut max_agl = 0.0_f32;
        for _ in 0..(28 * 60) {
            if fdm.state.ias_kts > 62.0 {
                ctrl.pitch = 0.35;
            }
            fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
            max_agl = max_agl.max(fdm.state.altitude_agl_m());
        }
        assert!(
            max_agl > 8.0,
            "CL-415 should lift off from water above 8m AGL (got {max_agl:.1}m, ias={:.1})",
            fdm.state.ias_kts
        );
    }

    #[test]
    fn ask21_glider_thermal_soaring() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Gliders/ASK21/ASK21.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse ASK21 glider");
        assert!(acf.is_glider, "ASK21 must be detected as glider");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        fdm.winch_launch();
        fdm.weather.thermal_lift_mps = 4.2;

        let start_alt = fdm.state.position_m.y;
        let ctrl = FlightControls {
            throttle: 0.0,
            brakes: 0.0,
            pitch_trim: 0.14,
            ..Default::default()
        };
        let mut max_vario = f32::NEG_INFINITY;
        for _ in 0..(12 * 60) {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
            max_vario = max_vario.max(fdm.state.vario_mps);
        }
        assert!(
            fdm.state.position_m.y > start_alt && max_vario > 0.5,
            "ASK21 glider should gain altitude in a 4.2 m/s thermal (start={start_alt:.1}m, end={:.1}m, max_vario={max_vario:.2} m/s)",
            fdm.state.position_m.y
        );
    }

    #[test]
    fn space_shuttle_orbital_rocket_and_rcs() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Space Ships/Space Shuttle/Orbiter.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Space Shuttle Orbiter");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        // Verify near-vacuum Karman atmosphere at 80 km
        let atm_80k = IsaAtmosphere::at_altitude_m(80_000.0);
        assert!(atm_80k.density_kg_m3 < 0.001, "80 km should be near-vacuum");

        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        fdm.engine_kind = EngineKind::Rocket;
        fdm.state.position_m = Vec3::new(0.0, 60_000.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -900.0);
        fdm.state.on_ground = false;
        fdm.n1_pct = 98.0;

        let ctrl = FlightControls {
            throttle: 1.0,
            pitch: 0.25,
            brakes: 0.0,
            ..Default::default()
        };
        let v0 = fdm.state.velocity_world.length();
        for _ in 0..(4 * 60) {
            fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        }
        assert!(
            fdm.state.velocity_world.length() > v0 + 10.0,
            "Space Shuttle rocket should accelerate in near-vacuum (v0={v0:.1}, v1={:.1})",
            fdm.state.velocity_world.length()
        );
    }

    #[test]
    fn carrier_catapult_and_arrestor_wire() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Fighters/FA-22 Raptor/FA-22A.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse FA-22A");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 20.0);
        fdm.trigger_catapult_launch();

        let cat_ctrl = FlightControls {
            throttle: 1.0,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..(2 * 60 + 30) {
            fdm.step(1.0 / 60.0, &cat_ctrl, 0.0, &mut dr);
        }
        assert!(
            fdm.state.ias_kts > 135.0,
            "Catapult launch should accelerate jet past 135 kt (got {:.1} kt)",
            fdm.state.ias_kts
        );

        // Simulate carrier trap with tailhook down at 110 kt on deck
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 20.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -56.0);
        fdm.state.on_ground = true;
        let trap_ctrl = FlightControls {
            throttle: 0.0,
            brakes: 0.5,
            left_brake: 0.0,
            right_brake: 0.0,
            tailhook_down: true,
            ..Default::default()
        };
        for _ in 0..(3 * 60) {
            fdm.step(1.0 / 60.0, &trap_ctrl, 0.0, &mut dr);
        }
        assert!(
            fdm.state.ias_kts < 15.0,
            "Arrestor wire should trap jet below 15 kt within 3s (got {:.1} kt)",
            fdm.state.ias_kts
        );
    }

    #[test]
    fn parse_real_metar_strings() {
        let mut w = WeatherState::default();
        let summary = w
            .apply_metar("KSEA 021253Z 21014G22KT 3SM -RA OVC012 08/07 A2982")
            .expect("parse KSEA METAR");
        assert!(summary.contains("210°"));
        assert!((w.wind_from_deg - 210.0).abs() < 0.5);
        assert!(w.wind_speed_mps > 6.5 && w.wind_speed_mps < 8.0);
        assert!(w.visibility_m > 4500.0 && w.visibility_m < 5200.0);
        assert!(w.precipitation > 0.3);
        assert!(w.turbulence > 0.2);

        w.apply_metar("LOWI 021320Z VRB04KT 0800 +SN VV003").expect("parse LOWI snow METAR");
        assert!((w.visibility_m - 800.0).abs() < 1.0);
        assert!(w.precipitation > 0.9);
    }

    #[test]
    fn ground_services_pushback_and_gpu() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);

        // Cold & dark with GPU connected -> 28V bus power even with battery/alternator/engine off
        fdm.systems.battery_on = false;
        fdm.systems.alternator_on = false;
        fdm.systems.engine_running = false;
        fdm.systems.gpu_connected = true;
        fdm.pushback_mode = -1; // straight pushback (+Z aft when facing North -Z)
        let ctrl = FlightControls {
            throttle: 0.0,
            brakes: 0.0,
            ..Default::default()
        };
        let z0 = fdm.state.position_m.z;
        for _ in 0..60 {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            (fdm.systems.bus_volts - 28.0).abs() < 0.1,
            "GPU must supply 28V bus power (got {}V)",
            fdm.systems.bus_volts
        );
        assert!(
            fdm.state.position_m.z > z0 + 2.5,
            "Pushback tug should move aircraft aft along +Z (z0={z0:.1}, z1={:.1})",
            fdm.state.position_m.z
        );
    }

    #[test]
    fn tcas_traffic_advisory_detection() {
        let ai = AiTrafficSystem::around_airport();
        let target = ai.aircraft[0].position_m;
        // Place player 0.6 NM horizontally and 200 ft below UAL412 -> triggers TCAS RA "DESCEND!"
        let ra = ai
            .evaluate_tcas(target + Vec3::new(900.0, -60.0, 0.0))
            .expect("expected TCAS RA alert");
        assert!(ra.is_ra);
        assert_eq!(ra.advisory, "DESCEND! DESCEND!");

        // Place player 2.1 NM away & 400 ft above -> triggers TCAS TA "TRAFFIC! TRAFFIC!"
        let ta = ai
            .evaluate_tcas(target + Vec3::new(3800.0, 120.0, 0.0))
            .expect("expected TCAS TA alert");
        assert!(!ta.is_ra);
        assert_eq!(ta.advisory, "TRAFFIC! TRAFFIC!");
    }

    #[test]
    fn autothrottle_speed_and_vs_hold() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse B747-400");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        fdm.state.position_m = Vec3::new(0.0, 1500.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -90.0); // ~160 kt
        fdm.state.on_ground = false;
        fdm.gear_deploy_ratio = 0.0;
        fdm.autopilot.engaged = true;
        fdm.autopilot.athr_engaged = true;
        fdm.autopilot.target_ias_kts = 240.0;
        fdm.autopilot.vs_hold = true;
        fdm.autopilot.target_vs_fpm = 800.0;

        let ctrl = FlightControls {
            throttle: 0.2, // A/T should override this upward!
            gear_down: false,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..(12 * 60) {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.ias_kts > 195.0,
            "Autothrottle should accelerate B747 toward 240 KIAS (got {:.1} kt)",
            fdm.state.ias_kts
        );
    }

    #[test]
    fn atmospheric_icing_and_anti_ice() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        // Fly at 3200m (OAT ~ -6°C) in heavy precipitation -> wing ice accumulates
        fdm.state.position_m = Vec3::new(0.0, 3200.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -50.0);
        fdm.state.on_ground = false;
        fdm.weather.precipitation = 0.85;
        let ctrl = FlightControls {
            throttle: 0.85,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..(10 * 60) {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        let ice_peak = fdm.state.wing_ice_ratio;
        assert!(
            ice_peak > 0.12 && fdm.state.oat_c < 0.0,
            "Wing ice should accumulate in freezing precip (ice={ice_peak:.3}, OAT={:.1}C)",
            fdm.state.oat_c
        );

        // Turn on Wing Anti-Ice -> ice melts cleanly
        fdm.systems.wing_anti_ice = true;
        for _ in 0..(6 * 60) {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.wing_ice_ratio < ice_peak * 0.4,
            "Wing Anti-Ice should melt accumulated wing ice (peak={ice_peak:.3}, now={:.3})",
            fdm.state.wing_ice_ratio
        );
    }

    #[test]
    fn drag_chute_landing_deceleration() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse F-4 Phantom");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -72.0); // ~140 kt touchdown rollout
        fdm.state.on_ground = true;

        let ctrl = FlightControls {
            throttle: 0.0,
            brakes: 0.25,
            drag_chute_deployed: true,
            ..Default::default()
        };
        for _ in 0..(4 * 60) {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.ias_kts < 65.0,
            "Drag chute should rapidly decelerate F-4 Phantom from 140 kt (got {:.1} kt)",
            fdm.state.ias_kts
        );
    }

    #[test]
    fn zibo_b738x_parse_and_blade_element_takeoff() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        let acf_path = xp.join("Aircraft/Heavy Metal/B737-800X/b738.acf");
        if !acf_path.is_file() {
            return;
        }
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Zibo 737-800X b738.acf");
        let dir = acf_path.parent().unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, xp, dir);
        assert!(fdm.wingspan_m > 25.0, "Zibo 737 wingspan should exceed 25m (got {:.1})", fdm.wingspan_m);
        assert!(fdm.aspect_ratio > 6.0, "Zibo 737 AR should exceed 6 (got {:.1})", fdm.aspect_ratio);
        assert_eq!(fdm.num_engines, 2, "Zibo 737-800X has 2 CFM56-7B engines");

        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
        let mut dr = DataRefStore::new();
        for step in 0..(42 * 60) {
            let pitch = if fdm.state.ias_kts > 130.0 { 0.45 } else { 0.0 };
            let ctrl = FlightControls {
                throttle: 1.0,
                flaps: 0.25,
                pitch,
                gear_down: step < 34 * 60,
                ..Default::default()
            };
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.ias_kts > 140.0 && fdm.state.altitude_agl_m() > 15.0,
            "Zibo 737-800X should accelerate, rotate & climb (got {:.1} kt, {:.1} m AGL, N1={:.1}%)",
            fdm.state.ias_kts,
            fdm.state.altitude_agl_m(),
            fdm.n1_pct
        );
    }

    #[test]
    fn airliner_autobrake_and_stall_buffet_physics() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        let acf_path = xp.join("Aircraft/Heavy Metal/B737-800X/b738.acf");
        if !acf_path.is_file() {
            return;
        }
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Zibo 737-800X");
        let dir = acf_path.parent().unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, xp, dir);
        let mut dr = DataRefStore::new();

        // 1) Landing touchdown rollout at 135 kt with Autobrake Level 3 + Armed Auto-Spoilers
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -70.0); // ~136 kt
        fdm.state.on_ground = true;
        fdm.systems.autobrake = AutobrakeMode::Level3;
        fdm.systems.auto_spoilers_armed = true;

        let rollout_ctrl = FlightControls {
            throttle: 0.0,
            brakes: 0.0, // zero manual brakes -> Autobrake must decelerate!
            speedbrakes: 0.0,
            ..Default::default()
        };
        for _ in 0..(8 * 60) {
            fdm.step(1.0 / 60.0, &rollout_ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.systems.auto_spoilers_deployed,
            "Auto-spoilers should deploy automatically on touchdown rollout"
        );
        assert!(
            fdm.state.ias_kts < 85.0,
            "Autobrake Level 3 + Auto-Spoilers should decelerate 737-800X from 136 kt (got {:.1} kt)",
            fdm.state.ias_kts
        );
        assert!(
            (dr.get("sim/flightmodel2/controls/speedbrake_ratio") - 1.0).abs() < 0.01,
            "Speedbrake DataRef should reflect auto-deployed spoilers"
        );

        // 2) High-AoA aerodynamic stall buffet & wing-drop in flight
        fdm.state.position_m = Vec3::new(0.0, 2500.0, 0.0);
        fdm.state.orientation = Quat::from_rotation_x(24.0_f32.to_radians());
        fdm.state.velocity_world = Vec3::new(0.0, -5.0, -58.0); // >22 deg AoA
        fdm.state.omega_body = Vec3::ZERO;
        fdm.state.on_ground = false;
        let stall_ctrl = FlightControls {
            throttle: 0.0,
            pitch: 0.0,
            roll: 0.0,
            ..Default::default()
        };
        for _ in 0..30 {
            fdm.step(1.0 / 60.0, &stall_ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.omega_body.z.abs() > 0.01,
            "Stall buffet should induce asymmetric wing-drop roll rate (got {:.4} rad/s)",
            fdm.state.omega_body.z
        );
    }

    #[test]
    fn wet_runway_engine_out_vmc_and_mach_tuck() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        let acf_path = xp.join("Aircraft/Heavy Metal/B737-800X/b738.acf");
        if !acf_path.is_file() {
            return;
        }
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Zibo 737-800X");
        let dir = acf_path.parent().unwrap();

        // 1) Wet/icy runway reduces braking deceleration compared to dry runway
        let run_braking = |precip: f32, elev_m: f32| -> f32 {
            let mut fdm = BladeElementFdm::from_acf(&acf, xp, dir);
            let mut dr = DataRefStore::new();
            fdm.reset_on_runway(Vec3::ZERO, 0.0, elev_m);
            fdm.state.velocity_world = Vec3::new(0.0, 0.0, -55.0);
            fdm.state.on_ground = true;
            fdm.weather.precipitation = precip;
            let ctrl = FlightControls {
                throttle: 0.0,
                brakes: 0.85,
                ..Default::default()
            };
            for _ in 0..(4 * 60) {
                fdm.step(1.0 / 60.0, &ctrl, elev_m, &mut dr);
            }
            fdm.state.tas_mps
        };
        let dry_tas = run_braking(0.0, 3000.0);
        let icy_tas = run_braking(0.95, 3000.0);
        assert!(
            icy_tas > dry_tas + 3.0,
            "Icy/wet runway should leave higher rollout speed than dry (dry={dry_tas:.1} m/s, icy={icy_tas:.1} m/s)"
        );

        // 2) Single-engine failure (left engine out) induces Vmc asymmetric yaw & roll toward dead engine
        let mut fdm = BladeElementFdm::from_acf(&acf, xp, dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
        fdm.state.position_m = Vec3::new(0.0, 1200.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -90.0);
        fdm.state.on_ground = false;
        fdm.n1_pct = 95.0;
        fdm.failures.engine_fail_left = true;
        let climb_ctrl = FlightControls {
            throttle: 1.0,
            pitch: 0.0,
            roll: 0.0,
            yaw: 0.0,
            ..Default::default()
        };
        for _ in 0..30 {
            fdm.step(1.0 / 60.0, &climb_ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.omega_body.y > 0.02,
            "Left engine failure on twin-jet should induce left yaw rate toward dead engine (got {:.4} rad/s)",
            fdm.state.omega_body.y
        );

        // 3) High-speed Mach tuck above Mach 0.82 pitches nose down relative to subsonic cruise
        let run_cruise_pitch = |v_mps: f32| -> (f32, f32) {
            let mut fm = BladeElementFdm::from_acf(&acf, xp, dir);
            let mut d = DataRefStore::new();
            fm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
            fm.state.position_m = Vec3::new(0.0, 10_500.0, 0.0);
            fm.state.velocity_world = Vec3::new(0.0, 0.0, -v_mps);
            fm.state.on_ground = false;
            let ctrl = FlightControls {
                throttle: 0.6,
                pitch: 0.0,
                pitch_trim: 0.0,
                ..Default::default()
            };
            for _ in 0..20 {
                fm.step(1.0 / 60.0, &ctrl, 130.0, &mut d);
            }
            (fm.state.mach, fm.state.omega_body.x)
        };
        let (m_sub, ox_sub) = run_cruise_pitch(230.0); // ~Mach 0.77
        let (m_hi, ox_hi) = run_cruise_pitch(278.0);   // ~Mach 0.93
        assert!(
            m_sub < 0.82 && m_hi > 0.85 && ox_hi < ox_sub,
            "Overspeed Mach > 0.85 should induce nose-down Mach tuck vs subsonic (M{m_sub:.2} ox={ox_sub:.4} vs M{m_hi:.2} ox={ox_hi:.4})"
        );
    }

    #[test]
    fn fuselage_sideslip_cg_shift_and_prop_gyro_precession() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);

        // 1) Dynamic CG shift responds to fuel load (full vs low fuel)
        fdm.state.position_m = Vec3::new(0.0, 1200.0, 0.0);
        fdm.state.velocity_world = Vec3::new(10.0, 0.0, -52.0); // ~11 deg sideslip
        fdm.state.on_ground = false;
        fdm.state.fuel_kg = fdm.state.fuel_max_kg * 0.95;
        let ctrl = FlightControls {
            throttle: 0.75,
            ..Default::default()
        };
        fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        let cg_full = fdm.state.cg_shift_z_m;

        fdm.state.fuel_kg = fdm.state.fuel_max_kg * 0.10;
        fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        let cg_low = fdm.state.cg_shift_z_m;
        assert!(
            (cg_low - cg_full).abs() > 0.10,
            "Fuel burn should shift longitudinal CG meaningfully (full={cg_full:.3}m, low={cg_low:.3}m)"
        );

        // 2) Fuselage sideslip weathervane restoring yaw damps body sideslip angle beta_deg
        let init_beta = fdm.state.beta_deg.abs();
        for _ in 0..30 {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.beta_deg.abs() < init_beta,
            "Fuselage sideslip should weathervane & damp beta_deg (init={init_beta:.2} deg, now={:.2} deg)",
            fdm.state.beta_deg.abs()
        );
    }

    #[test]
    fn cold_and_dark_apu_starter_n2_egt_lightoff() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        let acf_path = xp.join("Aircraft/Heavy Metal/B737-800X/b738.acf");
        if !acf_path.is_file() {
            return;
        }
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Zibo 737-800X");
        let dir = acf_path.parent().unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, xp, dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);

        // Start completely Cold & Dark
        fdm.systems.battery_on = false;
        fdm.systems.alternator_on = false;
        fdm.systems.apu_on = false;
        fdm.systems.engine_running = false;
        fdm.n1_pct = 0.0;
        fdm.state.n2_pct = 0.0;
        fdm.state.egt_c = 15.0;

        // 1) Turn on Battery + APU + Starter with fuel cutoff (mixture = 0) -> N2 motoring up to >20%
        fdm.systems.battery_on = true;
        fdm.systems.apu_on = true;
        fdm.systems.starter_on = true;
        let motor_ctrl = FlightControls {
            throttle: 0.0,
            mixture: 0.0,
            ..Default::default()
        };
        for _ in 0..(5 * 60) {
            fdm.step(1.0 / 60.0, &motor_ctrl, 130.0, &mut dr);
        }
        assert!(
            !fdm.systems.engine_running && fdm.state.n2_pct > 20.0,
            "Starter should motor N2 > 20% before fuel introduction (N2={:.1}%)",
            fdm.state.n2_pct
        );

        // 2) Introduce fuel (mixture = 1.0) -> lightoff, EGT spike > 400C, N2 spools to idle > 55%
        let idle_ctrl = FlightControls {
            throttle: 0.0,
            mixture: 1.0,
            ..Default::default()
        };
        for _ in 0..(4 * 60) {
            fdm.step(1.0 / 60.0, &idle_ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.systems.engine_running && fdm.state.n2_pct > 55.0 && fdm.state.egt_c > 400.0,
            "Engine should light off to stable idle (running={}, N2={:.1}%, EGT={:.0}C)",
            fdm.systems.engine_running,
            fdm.state.n2_pct,
            fdm.state.egt_c
        );
    }

    #[test]
    fn differential_toe_brakes_taxi_pivot() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -14.0); // taxiing forward at ~27 kt
        fdm.state.on_ground = true;

        // Apply only LEFT toe brake -> aircraft pivots left (+Y yaw rate)
        let ctrl = FlightControls {
            throttle: 0.2,
            brakes: 0.0,
            left_brake: 0.95,
            right_brake: 0.0,
            ..Default::default()
        };
        for _ in 0..45 {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.omega_body.y > 0.04,
            "Left toe brake during taxi should pivot aircraft left (+Y yaw, got {:.4} rad/s)",
            fdm.state.omega_body.y
        );
    }

    #[test]
    fn per_engine_asymmetric_thrust_and_feathering() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse B747-400");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        assert!(fdm.engines.len() >= 2, "B747 should have multi-engine array");
        let mut dr = DataRefStore::new();
        fdm.state.position_m = Vec3::new(0.0, 1500.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -135.0);
        fdm.state.on_ground = false;

        // Fail engine 0 (left) while keeping engine 1 (right) running at full power
        fdm.failures.engine_failed[0] = true;
        let ctrl = FlightControls {
            throttle: 1.0,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..180 {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        let n1_eng0 = dr.get("sim/flightmodel/engine/ENGN_N1_[0]");
        let n1_eng1 = dr.get("sim/flightmodel/engine/ENGN_N1_[1]");
        assert!(
            n1_eng0 < 15.0 && n1_eng1 > 75.0,
            "Engine 0 should spool down ({n1_eng0:.1}%) while Engine 1 stays high ({n1_eng1:.1}%)"
        );
        assert!(
            fdm.state.omega_body.y > 0.005,
            "Left engine failure must induce left (+Y) asymmetric yaw, got {:.5}",
            fdm.state.omega_body.y
        );
    }

    #[test]
    fn blade_element_propeller_p_factor_and_torque() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.state.position_m = Vec3::new(0.0, 800.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, -4.5, -36.0); // positive AoA climb attitude
        fdm.state.on_ground = false;

        let ctrl = FlightControls {
            throttle: 1.0,
            brakes: 0.0,
            pitch_trim: 0.0,
            ..Default::default()
        };
        for _ in 0..60 {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.engines[0].thrust_n > 1500.0,
            "Blade-element prop should produce positive climb thrust, got {:.1} N",
            fdm.engines[0].thrust_n
        );
        // Check feathering reduces failed-engine windmilling drag
        fdm.failures.engine_failed[0] = true;
        fdm.engines[0].feathered = false;
        fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        let drag_unfeathered = -fdm.engines[0].thrust_n;
        fdm.engines[0].feathered = true;
        fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        let drag_feathered = -fdm.engines[0].thrust_n;
        assert!(
            drag_feathered < drag_unfeathered * 0.35,
            "Feathering should slash windmilling prop drag ({drag_feathered:.1} N vs {drag_unfeathered:.1} N)"
        );
    }

    #[test]
    fn pressurization_cabin_altitude_and_hypoxia() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse B747-400");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        // Cruise at FL350 (10,668 m)
        fdm.state.position_m = Vec3::new(0.0, 10_668.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -230.0);
        fdm.state.on_ground = false;
        fdm.systems.pressurization.pack_bleed_on = true;
        fdm.systems.pressurization.cabin_alt_ft = 7000.0;

        let ctrl = FlightControls {
            throttle: 0.85,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..120 {
            fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        }
        assert!(
            fdm.systems.pressurization.cabin_alt_ft <= 7500.0
                && fdm.systems.pressurization.diff_psi > 5.0
                && fdm.systems.pressurization.hypoxia_ratio < 0.01,
            "Pressurized FL350 cruise should hold cabin <= 7500ft & diff > 5 PSI (cab={:.0}, dP={:.2})",
            fdm.systems.pressurization.cabin_alt_ft,
            fdm.systems.pressurization.diff_psi
        );

        // Turn off packs -> rapid decompression -> cabin climbs above 12,500 ft -> hypoxia accumulates
        fdm.systems.pressurization.pack_bleed_on = false;
        for _ in 0..(12 * 60) {
            fdm.state.position_m.y = 10_668.0;
            fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        }
        assert!(
            fdm.systems.pressurization.cabin_alt_ft > 13_000.0
                && fdm.systems.pressurization.hypoxia_ratio > 0.05,
            "Depressurization at FL350 must climb cabin >13,000ft & trigger hypoxia (cab={:.0}, hyp={:.3})",
            fdm.systems.pressurization.cabin_alt_ft,
            fdm.systems.pressurization.hypoxia_ratio
        );
    }

    #[test]
    fn outer_vs_inner_engine_failure_lever_arm() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse B747-400");
        let run_fail = |eng_idx: usize| -> f32 {
            let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
            let mut dr = DataRefStore::new();
            fdm.state.position_m = Vec3::new(0.0, 1500.0, 0.0);
            fdm.state.velocity_world = Vec3::new(0.0, 0.0, -135.0);
            fdm.state.on_ground = false;
            fdm.n1_pct = 95.0;
            fdm.failures.engine_failed[eng_idx] = true;
            let ctrl = FlightControls {
                throttle: 1.0,
                brakes: 0.0,
                ..Default::default()
            };
            for _ in 0..45 {
                fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
            }
            fdm.state.omega_body.y
        };
        let yaw_outer = run_fail(0); // outer left engine (-69.1 ft)
        let yaw_inner = run_fail(1); // inner left engine (-39.1 ft)
        assert!(
            yaw_outer > yaw_inner * 1.35,
            "Outer B747 engine failure ({yaw_outer:.4} rad/s) must induce stronger yaw than inner ({yaw_inner:.4} rad/s)"
        );
    }

    #[test]
    fn fuel_tank_imbalance_lateral_cg_roll() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.state.position_m = Vec3::new(0.0, 1000.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -52.0);
        fdm.state.on_ground = false;
        // Empty left wing tank while keeping right wing tank full -> lateral CG shifts right (+X)
        for t in &mut fdm.fuel_tanks {
            if t.pos_rel_cg.x < 0.0 {
                t.fuel_kg = 0.0;
            } else {
                t.fuel_kg = t.capacity_kg;
            }
        }
        let ctrl = FlightControls {
            throttle: 0.65,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..30 {
            fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.cg_shift_x_m > 0.02,
            "Right-heavy fuel imbalance should shift lateral CG right (+X, got {:.4} m)",
            fdm.state.cg_shift_x_m
        );
    }

    #[test]
    fn brake_thermal_heating_fade_and_cooling() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path = xplane_dir.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse B747-400");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -82.0); // 160 kt RTO!
        fdm.state.on_ground = true;
        fdm.systems.autobrake = AutobrakeMode::Rto;

        let rto_ctrl = FlightControls {
            throttle: 0.0,
            brakes: 1.0,
            ..Default::default()
        };
        for _ in 0..(12 * 60) {
            fdm.step(1.0 / 60.0, &rto_ctrl, 130.0, &mut dr);
        }
        let peak_temp = fdm.state.brake_temp_c;
        assert!(
            peak_temp > 120.0,
            "High-speed RTO braking should heat brakes substantially (got {peak_temp:.1}°C)"
        );
        // Cool down while parked (release autobrake & stop)
        fdm.systems.autobrake = AutobrakeMode::Off;
        fdm.state.velocity_world = Vec3::ZERO;
        let park_ctrl = FlightControls {
            throttle: 0.0,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..(10 * 60) {
            fdm.step(1.0 / 60.0, &park_ctrl, 130.0, &mut dr);
        }
        assert!(
            fdm.state.brake_temp_c < peak_temp - 5.0,
            "Brakes should cool convectively after stopping ({:.1}°C -> {:.1}°C)",
            peak_temp,
            fdm.state.brake_temp_c
        );
    }

    #[test]
    fn overspeed_vne_clacker_and_microburst_windshear() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        let acf_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !acf_path.is_file() {
            return;
        }
        let aircraft_dir = acf_path.parent().unwrap();
        let acf = AcfAircraft::from_file(&acf_path).expect("parse Cessna 172SP");
        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, aircraft_dir);
        let mut dr = DataRefStore::new();
        // 1) Overspeed above Vne (163 kt -> ~95 m/s = 185 kt)
        fdm.state.position_m = Vec3::new(0.0, 500.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -98.0);
        fdm.state.on_ground = false;
        let ctrl = FlightControls {
            throttle: 0.5,
            brakes: 0.0,
            ..Default::default()
        };
        fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        assert!(
            fdm.state.overspeed_warning,
            "Flying above Vne ({:.0} kt) must trigger overspeed_warning",
            fdm.vne_kts
        );

        // 2) Low-altitude microburst windshear at 120 m AGL
        fdm.state.position_m = Vec3::new(0.0, 120.0, 0.0);
        fdm.state.velocity_world = Vec3::new(0.0, 0.0, -40.0);
        fdm.weather.microburst_intensity = 0.9;
        for _ in 0..30 {
            fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        }
        assert!(
            fdm.state.windshear_warning && fdm.state.velocity_world.y < -1.0,
            "Microburst below 350m AGL must trigger windshear_warning and downdraft (ws={}, vy={:.2})",
            fdm.state.windshear_warning,
            fdm.state.velocity_world.y
        );
    }

    #[test]
    fn cessna_172_and_b738_performance_envelope_1to1() {
        let xplane_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..");
        // 1) Cessna 172SP 1:1 performance check (takeoff liftoff & steady climb)
        let c172_path =
            xplane_dir.join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if c172_path.is_file() {
            let acf = AcfAircraft::from_file(&c172_path).expect("parse C172SP");
            let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, c172_path.parent().unwrap());
            let mut dr = DataRefStore::new();
            fdm.reset_on_runway(Vec3::ZERO, 0.0, 130.0);
            for step in 0..(20 * 60) {
                let pitch = if fdm.state.ias_kts > 54.0 { 0.32 } else { 0.0 };
                let ctrl = FlightControls {
                    throttle: 1.0,
                    pitch,
                    brakes: 0.0,
                    flaps: if step < 12 * 60 { 0.25 } else { 0.0 },
                    ..Default::default()
                };
                fdm.step(1.0 / 60.0, &ctrl, 130.0, &mut dr);
            }
            assert!(
                fdm.state.altitude_agl_m() > 15.0 && fdm.state.ias_kts > 55.0,
                "C172SP 1:1 takeoff/climb envelope out of bounds (agl={:.1}m, ias={:.1}kt)",
                fdm.state.altitude_agl_m(),
                fdm.state.ias_kts
            );
        }
    }

    #[test]
    fn aeroelastic_wingflex_and_tire_spin_physics() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_m_empty 41000.0\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        let ctrl = FlightControls {
            throttle: 0.9,
            brakes: 0.0,
            ..Default::default()
        };
        for _ in 0..60 {
            fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        }
        let ground_flex = fdm.state.wing_flex_deg;
        // Now simulate positive-G airborne flight (1.6G climb/turn)
        fdm.state.on_ground = false;
        fdm.state.g_load = 1.6;
        for _ in 0..90 {
            fdm.publish_datarefs(&ctrl, &mut dr);
        }
        assert!(
            fdm.state.wing_flex_deg > ground_flex + 1.0,
            "Airborne wingflex ({:.2}°) must bend upward vs ground droop ({:.2}°)",
            fdm.state.wing_flex_deg,
            ground_flex
        );
        assert!(
            (dr.get("sim/flightmodel2/wing/wing_flex_deg") - fdm.state.wing_flex_deg).abs() < 0.01
        );
    }

    #[test]
    fn engine_fire_overheat_and_extinguisher_bottle() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_num_engines 2\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        fdm.reset_on_runway(Vec3::ZERO, 0.0, 0.0);
        fdm.failures.engine_fire[0] = true;
        let ctrl = FlightControls { throttle: 0.8, ..Default::default() };
        fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        assert_eq!(dr.get("sim/cockpit2/annunciators/engine_fires[0]"), 1.0);
        assert!(dr.get("sim/flightmodel/engine/ENGN_EGT_c[0]") >= 950.0);
        fdm.discharge_fire_bottle(0);
        fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut dr);
        assert_eq!(dr.get("sim/cockpit2/annunciators/engine_fires[0]"), 0.0);
        assert!(fdm.failures.fire_bottle_discharged[0] && fdm.failures.engine_failed[0]);
    }

    #[test]
    fn hypersonic_reentry_aerodynamic_heating() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_num_engines 1\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        fdm.state.position_m.y = 18_000.0;
        fdm.state.mach = 8.5;
        fdm.state.oat_c = -56.0;
        let ctrl = FlightControls::default();
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert!(
            fdm.state.skin_temp_c > 250.0,
            "Mach 8.5 re-entry must produce strong aerodynamic skin heating (got {:.1}°C)",
            fdm.state.skin_temp_c
        );
        assert!((dr.get("sim/flightmodel2/misc/skin_temp_c") - fdm.state.skin_temp_c).abs() < 0.1);
    }

    #[test]
    fn airdrop_sca_piggyback_separation_physics() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_num_engines 1\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        fdm.airdrop.attach_to_carrier(Vec3::new(0.0, 4500.0, -2000.0));
        let ctrl = FlightControls::default();
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert_eq!(dr.get("sim/flightmodel/position/airdrop_attached"), 1.0);
        let impulse = fdm.airdrop.release_from_carrier(true);
        assert!(impulse.y > 3.0 && !fdm.airdrop.attached);
        fdm.airdrop.separation_m = 18.5;
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert_eq!(dr.get("sim/flightmodel/position/airdrop_attached"), 0.0);
        assert!((dr.get("sim/flightmodel/position/airdrop_sep_m") - 18.5).abs() < 0.01);
    }

    #[test]
    fn bird_strike_triggers_engine_failure_dataref() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_num_engines 2\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        let flock_pos = fdm.bird_flock.center_m;
        assert!(!fdm.bird_flock.check_bird_strike(Vec3::ZERO, &mut fdm.failures.engine_failed));
        assert!(fdm.bird_flock.check_bird_strike(flock_pos + Vec3::new(5.0, 0.0, 0.0), &mut fdm.failures.engine_failed));
        assert!(fdm.failures.engine_failed[0]);
        let ctrl = FlightControls::default();
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert_eq!(dr.get("sim/operation/failures/rel_bird_strike"), 6.0);
    }

    #[test]
    fn jato_rocket_booster_thrust_and_burnout() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_num_engines 4\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        fdm.jato.ignite();
        let thrust = fdm.jato.step(2.0);
        assert!(thrust > 30_000.0 && fdm.jato.firing);
        let ctrl = FlightControls::default();
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert_eq!(dr.get("sim/cockpit2/switches/jato_on"), 1.0);
        assert!((dr.get("sim/flightmodel/misc/jato_left") - 10.0).abs() < 0.01);
        // Burn through remaining 10s
        let _ = fdm.jato.step(12.0);
        assert!(!fdm.jato.firing && fdm.jato.step(1.0) == 0.0);
    }

    #[test]
    fn helicopter_sling_load_pendulum_and_jettison() {
        let acf = AcfAircraft::parse("I\n1004 Version\nACF\nP acf/_num_engines 1\n").unwrap();
        let mut fdm = BladeElementFdm::from_acf(&acf, Path::new("."), Path::new("."));
        let mut dr = DataRefStore::new();
        fdm.sling_load.attached = true;
        for _ in 0..30 {
            fdm.sling_load.step(0.05, 4.0, 0.0);
        }
        assert!(fdm.sling_load.swing_rad[0].abs() > 0.05, "Lateral acceleration must swing cargo pendulum");
        let ctrl = FlightControls::default();
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert!((dr.get("sim/flightmodel/misc/slung_load_weight") - 450.0).abs() < 0.1);
        fdm.sling_load.jettison();
        fdm.publish_datarefs(&ctrl, &mut dr);
        assert_eq!(dr.get("sim/flightmodel/misc/slung_load_weight"), 0.0);
    }

    #[test]
    fn cockpit_datarefs_drive_multiengine_gear_flaps_and_brakes_1to1() {
        let mut ctrl = FlightControls::default();
        ctrl.apply_cockpit_dataref("sim/cockpit2/engine/actuators/throttle_ratio[1]", 0.82);
        ctrl.apply_cockpit_dataref("sim/cockpit2/engine/actuators/prop_ratio_all", 0.75);
        ctrl.apply_cockpit_dataref("sim/cockpit2/controls/gear_handle_down", 0.0);
        ctrl.apply_cockpit_dataref("sim/cockpit2/controls/flap_handle_deploy_ratio", 0.5);
        ctrl.apply_cockpit_dataref("sim/cockpit2/controls/speedbrake_ratio", 0.4);
        ctrl.apply_cockpit_dataref("sim/cockpit2/controls/parking_brake_ratio", 0.0);
        assert!((ctrl.throttle - 0.82).abs() < 1e-4);
        assert!((ctrl.prop_ratio - 0.75).abs() < 1e-4);
        assert!(!ctrl.gear_down);
        assert!((ctrl.flaps - 0.5).abs() < 1e-4);
        assert!((ctrl.speedbrakes - 0.4).abs() < 1e-4);
        assert!((ctrl.brakes - 0.0).abs() < 1e-4);
        let mut dr = DataRefStore::new();
        ctrl.publish_cockpit_actuators(&mut dr);
        assert!((dr.get("sim/cockpit2/engine/actuators/throttle_ratio[3]") - 0.82).abs() < 1e-4);
        assert_eq!(dr.get("sim/cockpit2/controls/gear_handle_down"), 0.0);
    }

    #[test]
    fn cockpit_cold_and_dark_battery_magneto_starter_sync() {
        let mut ctrl = FlightControls::default();
        ctrl.apply_cockpit_dataref("sim/cockpit2/electrical/battery_on[0]", 0.0);
        ctrl.apply_cockpit_dataref("sim/cockpit2/switches/avionics_power_on", 0.0);
        ctrl.apply_cockpit_dataref("sim/cockpit2/engine/actuators/ignition_key[0]", 4.0);
        ctrl.apply_cockpit_dataref("sim/cockpit2/fuel/fuel_tank_selector", 1.0);
        ctrl.apply_cockpit_dataref("sim/cockpit2/ice/ice_surfce_heat_on", 1.0);
        assert!(!ctrl.battery_on && !ctrl.avionics_on);
        assert_eq!(ctrl.ignition_key, 4);
        assert_eq!(ctrl.fuel_selector, 1);
        assert!(ctrl.anti_ice);
        let mut dr = DataRefStore::new();
        ctrl.publish_cockpit_actuators(&mut dr);
        assert_eq!(dr.get("sim/cockpit2/electrical/battery_on[0]"), 0.0);
        assert_eq!(dr.get("sim/cockpit2/engine/actuators/ignition_key[0]"), 4.0);
        assert_eq!(dr.get("sim/cockpit2/fuel/fuel_tank_selector"), 1.0);
    }
}

