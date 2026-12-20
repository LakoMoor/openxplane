use glam::Vec3;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use thiserror::Error;

pub const FT_TO_M: f32 = 0.3048;
pub const LB_TO_KG: f32 = 0.45359237;
pub const HP_TO_WATTS: f32 = 745.699_9;

#[derive(Debug, Error)]
pub enum AcfError {
    #[error("failed to read .acf file: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid .acf format")]
    InvalidFormat,
}

#[derive(Debug, Clone)]
pub struct AcfWing {
    pub index: usize,
    /// Root position in meters, X-Plane body coordinates (+X right, +Y up, +Z aft)
    pub root_pos_m: Vec3,
    pub root_chord_m: f32,
    pub tip_chord_m: f32,
    pub semi_len_m: f32,
    pub dihedral_deg: f32,
    pub sweep_deg: f32,
    pub incidence_deg: f32,
    /// Per-element spanwise incidence twist (washout) from `_wing/{idx}/_incid_el/{e}`
    pub incidences_deg: Vec<f32>,
    /// -1.0 for left wing, +1.0 for right wing
    pub side_mult: f32,
    pub elements: usize,
    pub airfoil_root: String,
    pub airfoil_tip: String,
    pub aileron_mask: Vec<bool>,
    pub elevator_mask: Vec<bool>,
    pub rudder_mask: Vec<bool>,
    pub flap_mask: Vec<bool>,
}

#[derive(Debug, Clone)]
pub struct AcfGear {
    pub index: usize,
    pub gear_type: i32,
    /// Attachment point in meters (+X right, +Y up, +Z aft)
    pub pos_m: Vec3,
    pub leg_len_m: f32,
    pub tire_radius_m: f32,
    pub lat_angle_deg: f32,
    pub lon_angle_deg: f32,
    pub spring_const: f32,
    pub damping_const: f32,
    pub has_brakes: bool,
    pub steer_deg_low_speed: f32,
}

#[derive(Debug, Clone)]
pub struct AcfAttachedObj {
    pub index: usize,
    pub filename: String,
    /// Offset in feet converted to meters
    pub offset_m: Vec3,
    pub phi_deg: f32,
    pub the_deg: f32,
    pub psi_deg: f32,
}

/// Conditional visibility rule (`SHOW_EQUAL`, `SHOW_LESS`, `SHOW_GREATER`, `SHOW_NOT_EQUAL`)
/// on a panel instrument in `.acf`.
#[derive(Debug, Clone)]
pub enum PanelShowOp {
    Equal,
    NotEqual,
    Less,
    Greater,
}

#[derive(Debug, Clone)]
pub struct PanelShowCondition {
    pub op: PanelShowOp,
    pub value: f32,
    pub dataref: String,
}

impl PanelShowCondition {
    pub fn is_satisfied(&self, current_val: f32) -> bool {
        match self.op {
            PanelShowOp::Equal => (current_val - self.value).abs() < 0.01,
            PanelShowOp::NotEqual => (current_val - self.value).abs() >= 0.01,
            PanelShowOp::Less => current_val < self.value,
            PanelShowOp::Greater => current_val > self.value,
        }
    }
}

/// Instrument placement parsed from `PANEL_3D_BEGIN` or `PANEL_2D_BEGIN` in an `.acf` file.
#[derive(Debug, Clone)]
pub struct AcfPanelInstrument {
    pub kind: String,
    pub name: String,
    pub image: String,
    pub pos_x: f32,
    pub pos_y: f32,
    pub size: f32,
    pub dataref: String,
    pub digits: u8,
    pub decimals: u8,
    pub keyframes: Vec<(f32, f32)>,
    pub show_conditions: Vec<PanelShowCondition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    Piston,
    Turboprop,
    Jet,
    Rocket,
    Electric,
}

impl EngineKind {
    pub fn from_acf_type(raw: &str) -> Self {
        let u = raw.to_ascii_uppercase();
        if u.starts_with("JET") {
            EngineKind::Jet
        } else if u.starts_with("TRB") {
            EngineKind::Turboprop
        } else if u.starts_with("ROC") {
            EngineKind::Rocket
        } else if u.starts_with("ELC") || u.starts_with("ELEC") {
            EngineKind::Electric
        } else {
            EngineKind::Piston
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            EngineKind::Piston => "Piston",
            EngineKind::Turboprop => "Turboprop",
            EngineKind::Jet => "Jet",
            EngineKind::Rocket => "Rocket",
            EngineKind::Electric => "Electric",
        }
    }
}

/// True per-engine 3D mounting & propeller geometry parsed from `_part/{0..7}` and `_prop/{0..7}`.
#[derive(Debug, Clone)]
pub struct AcfEngineSpec {
    pub index: usize,
    /// Mounting position in meters (+X right, +Y up, +Z aft)
    pub pos_m: Vec3,
    /// Propeller radius in meters (`_part/{i}/_part_rad`)
    pub prop_radius_m: f32,
    /// Propeller rotation direction (`+1.0` CW, `-1.0` CCW for counter-rotating twins)
    pub prop_dir: f32,
    pub num_blades: f32,
}

/// Fuel tank geometry & capacity fraction parsed from `acf/_tank_*`.
#[derive(Debug, Clone)]
pub struct AcfFuelTank {
    pub index: usize,
    pub ratio: f32,
    /// Tank CG in meters (+X right, +Y up, +Z aft)
    pub pos_m: Vec3,
}

/// Custom round-gauge sweep limits parsed from X-Plane 10 `.acf` (`P acf/_cus_rnd_*`).
#[derive(Debug, Clone, Copy)]
pub struct CustomGaugeLimit {
    pub lo_val: f32,
    pub hi_val: f32,
    pub lo_ang_deg: f32,
    pub hi_ang_deg: f32,
}

impl CustomGaugeLimit {
    /// Linearly map a live gauge value into its exact Plane Maker needle angle (degrees CW).
    pub fn angle_deg(&self, val: f32) -> f32 {
        let span = self.hi_val - self.lo_val;
        if span.abs() < 1e-6 {
            return self.lo_ang_deg;
        }
        let t = ((val - self.lo_val) / span).clamp(0.0, 1.0);
        self.lo_ang_deg + (self.hi_ang_deg - self.lo_ang_deg) * t
    }
}

#[derive(Debug, Clone)]
pub struct AcfAircraft {
    pub version: u32,
    pub name: String,
    pub description: String,
    pub empty_mass_kg: f32,
    pub max_mass_kg: f32,
    pub fuel_max_kg: f32,
    pub cg_m: Vec3,
    pub pilot_eye_m: Vec3,
    pub num_engines: usize,
    pub engine_kind: EngineKind,
    pub max_power_watts: f32,
    /// Per-engine max static jet/rocket thrust in pounds-force (`acf/_thrust_max_limit`)
    pub max_thrust_lbf: f32,
    /// Reverse thrust throttle ratio (`acf/_throt_max_rev`)
    pub max_reverse_ratio: f32,
    pub has_retract_gear: bool,
    pub is_helicopter: bool,
    pub has_afterburner: bool,
    pub has_vtol: bool,
    pub is_seaplane: bool,
    pub is_glider: bool,
    pub design_prop_rpm: f32,
    /// Airframe structural & flap operating limits from `.acf`
    pub vne_kts: f32,
    pub vfe_kts: f32,
    pub vso_kts: f32,
    pub mmo: f32,
    pub engine_specs: Vec<AcfEngineSpec>,
    pub fuel_tanks: Vec<AcfFuelTank>,
    pub wings: Vec<AcfWing>,
    pub gears: Vec<AcfGear>,
    pub attached_objs: Vec<AcfAttachedObj>,
    pub panel_instruments: Vec<AcfPanelInstrument>,
    pub panel_uses_3d_origin: bool,
    /// Plane Maker custom round-gauge needle limits indexed by X-Plane 10 limit slot (`0..49`).
    pub custom_round_limits: HashMap<u8, CustomGaugeLimit>,
    pub properties: HashMap<String, String>,
}

impl AcfAircraft {
    pub fn from_file(path: &Path) -> Result<Self, AcfError> {
        let content = fs::read_to_string(path)?;
        Self::parse(&content)
    }

    pub fn parse(content: &str) -> Result<Self, AcfError> {
        let mut lines = content.lines();
        let _endian = lines.next().ok_or(AcfError::InvalidFormat)?;
        let version_line = lines.next().ok_or(AcfError::InvalidFormat)?;
        let version = version_line
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(1004);

        let mut props: HashMap<String, String> = HashMap::new();
        for line in lines {
            if let Some(rest) = line.strip_prefix("P ") {
                if let Some((key, val)) = rest.split_once(' ') {
                    props.insert(key.trim().to_string(), val.trim().to_string());
                }
            }
        }

        if props.is_empty() {
            return Err(AcfError::InvalidFormat);
        }

        let get_f32 = |k: &str, default: f32| -> f32 {
            props
                .get(k)
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(default)
        };
        let get_i32 = |k: &str, default: i32| -> i32 {
            props
                .get(k)
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(default)
        };
        let get_str = |k: &str| -> String { props.get(k).cloned().unwrap_or_default() };

        let name = {
            let n = get_str("acf/_name");
            if n.is_empty() {
                "Unnamed Aircraft".to_string()
            } else {
                n
            }
        };
        let description = get_str("acf/_descrip");
        let empty_mass_kg = get_f32("acf/_m_empty", 1721.0) * LB_TO_KG;
        let max_mass_kg = get_f32("acf/_m_max", 2558.0) * LB_TO_KG;
        let fuel_max_kg = get_f32("acf/_m_fuel_max_tot", 350.0) * LB_TO_KG;

        let cg_m = Vec3::new(
            0.0,
            get_f32("acf/_cgY", 0.3) * FT_TO_M,
            get_f32("acf/_cgZ", 3.3) * FT_TO_M,
        );
        let pilot_eye_m = Vec3::new(
            get_f32("acf/_pe_xyz/0", -0.8) * FT_TO_M,
            get_f32("acf/_pe_xyz/1", 1.5) * FT_TO_M,
            get_f32("acf/_pe_xyz/2", 3.5) * FT_TO_M,
        );

        let raw_num_engines = get_i32("acf/_num_engn", 1).max(0) as usize;
        let num_engines = raw_num_engines.max(1);
        let engine_kind = EngineKind::from_acf_type(&get_str("_engn/0/_type"));
        let max_power_hp = get_f32("acf/_power_max_limit", 180.0).max(50.0);
        let max_power_watts = max_power_hp * HP_TO_WATTS;
        let max_thrust_lbf = get_f32("acf/_thrust_max_limit", 0.0).max(0.0);
        let max_reverse_ratio = get_f32("acf/_throt_max_rev", 0.0).clamp(0.0, 1.0);
        let has_retract_gear = (0..10).any(|i| get_i32(&format!("_gear/{i}/_gear_can_retract"), 0) != 0);
        let prop0_type = get_i32("_prop/0/_prop_type", 0);
        let is_helicopter = prop0_type == 3 || prop0_type == 5;
        let eng0_raw = get_str("_engn/0/_type");
        let has_afterburner = eng0_raw.eq_ignore_ascii_case("JET_LOB")
            || get_f32("acf/_ab_max", 0.0) > 100.0;
        let has_vtol = get_i32("acf/_vect_EQ", 0) != 0;
        let is_seaplane = get_i32("acf/_start_on_water", 0) != 0;
        let is_glider = raw_num_engines == 0 && !is_helicopter;
        let design_prop_rpm = get_f32("_prop/0/_des_rpm_prp", 2550.0).max(1000.0);
        let vne_kts = get_f32("acf/_Vne_kts", if engine_kind == EngineKind::Jet { 360.0 } else { 170.0 }).max(90.0);
        let vfe_kts = get_f32("acf/_Vfe1_kts", get_f32("acf/_Vfem_kts", 110.0)).max(65.0);
        let vso_kts = get_f32("acf/_Vso_kts", 50.0).max(25.0);
        let mmo = get_f32("acf/_Mmo", if engine_kind == EngineKind::Jet { 0.86 } else { 0.45 }).max(0.25);

        // Extract true per-engine 3D positions & propeller geometry from `_part/0..7` and `_prop/0..7`
        let mut engine_specs = Vec::with_capacity(num_engines.min(8));
        for i in 0..num_engines.min(8) {
            let pos_m = Vec3::new(
                get_f32(&format!("_part/{i}/_part_x"), 0.0) * FT_TO_M,
                get_f32(&format!("_part/{i}/_part_y"), 0.0) * FT_TO_M,
                get_f32(&format!("_part/{i}/_part_z"), 0.0) * FT_TO_M,
            );
            let prop_radius_m = (get_f32(&format!("_part/{i}/_part_rad"), 3.1) * FT_TO_M).clamp(0.45, 4.5);
            let prop_dir = if get_f32(&format!("_prop/{i}/_prop_dir"), 1.0) < 0.0 {
                -1.0
            } else {
                1.0
            };
            let num_blades = get_f32(&format!("_prop/{i}/_num_blades"), 2.0).clamp(2.0, 8.0);
            engine_specs.push(AcfEngineSpec {
                index: i,
                pos_m,
                prop_radius_m,
                prop_dir,
                num_blades,
            });
        }

        // Extract fuel tanks (`acf/_tank_rat/{i}`, `acf/_tank_lat/vert/long/{i}`)
        let mut fuel_tanks = Vec::new();
        for i in 0..9 {
            let ratio = get_f32(&format!("acf/_tank_rat/{i}"), 0.0);
            if ratio > 0.001 {
                let pos_m = Vec3::new(
                    get_f32(&format!("acf/_tank_lat/{i}"), 0.0) * FT_TO_M,
                    get_f32(&format!("acf/_tank_vert/{i}"), cg_m.y / FT_TO_M) * FT_TO_M,
                    get_f32(&format!("acf/_tank_long/{i}"), cg_m.z / FT_TO_M) * FT_TO_M,
                );
                fuel_tanks.push(AcfFuelTank {
                    index: i,
                    ratio,
                    pos_m,
                });
            }
        }
        if fuel_tanks.is_empty() {
            // Default symmetric left & right wing tanks
            fuel_tanks.push(AcfFuelTank {
                index: 0,
                ratio: 0.5,
                pos_m: Vec3::new(-1.8, cg_m.y, cg_m.z),
            });
            fuel_tanks.push(AcfFuelTank {
                index: 1,
                ratio: 0.5,
                pos_m: Vec3::new(1.8, cg_m.y, cg_m.z),
            });
        }

        // Extract wings (indices 8..56 are aerodynamic surfaces; 0..7 are propellers/rotors)
        let mut wing_indices: BTreeMap<usize, ()> = BTreeMap::new();
        for key in props.keys() {
            if let Some(rest) = key.strip_prefix("_wing/") {
                if let Some((idx_str, _)) = rest.split_once('/') {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx >= 8 {
                            wing_indices.insert(idx, ());
                        }
                    }
                }
            }
        }

        let mut wings = Vec::new();
        for idx in wing_indices.keys().copied() {
            let exists = get_i32(&format!("_part/{idx}/_part_specs_eq"), 0) != 0;
            let semi_len_ft = get_f32(&format!("_wing/{idx}/_semilen_SEG"), 0.0);
            if !exists || semi_len_ft <= 0.05 {
                continue;
            }

            let elements = (get_i32(&format!("_wing/{idx}/_els"), 5).clamp(1, 10)) as usize;
            let root_pos_m = Vec3::new(
                get_f32(&format!("_part/{idx}/_part_x"), 0.0) * FT_TO_M,
                get_f32(&format!("_part/{idx}/_part_y"), 0.0) * FT_TO_M,
                get_f32(&format!("_part/{idx}/_part_z"), 0.0) * FT_TO_M,
            );
            let root_chord_m = get_f32(&format!("_wing/{idx}/_Croot"), 4.0) * FT_TO_M;
            let tip_chord_m = get_f32(&format!("_wing/{idx}/_Ctip"), 3.0) * FT_TO_M;
            let dihedral_deg = get_f32(&format!("_wing/{idx}/_dihed_design"), 0.0);
            let sweep_deg = get_f32(&format!("_wing/{idx}/_sweep_design"), 0.0);
            let incidence_deg = get_f32(&format!("_wing/{idx}/_incid_el/0"), 0.0);
            let incidences_deg: Vec<f32> = (0..elements)
                .map(|e| get_f32(&format!("_wing/{idx}/_incid_el/{e}"), incidence_deg))
                .collect();
            let side_mult = get_f32(&format!("_wing/{idx}/_is_right_mult"), 1.0);
            let airfoil_root = get_str(&format!("_wing/{idx}/_afl_file_R0"));
            let airfoil_tip = get_str(&format!("_wing/{idx}/_afl_file_T0"));

            let read_mask = |prefix: &str| -> Vec<bool> {
                (0..elements)
                    .map(|e| get_i32(&format!("_wing/{idx}/{prefix}/{e}"), 0) != 0)
                    .collect()
            };

            wings.push(AcfWing {
                index: idx,
                root_pos_m,
                root_chord_m,
                tip_chord_m,
                semi_len_m: semi_len_ft * FT_TO_M,
                dihedral_deg,
                sweep_deg,
                incidence_deg,
                incidences_deg,
                side_mult,
                elements,
                airfoil_root,
                airfoil_tip,
                aileron_mask: read_mask("_ailn1"),
                elevator_mask: read_mask("_elev1"),
                rudder_mask: read_mask("_rudd1"),
                flap_mask: read_mask("_flap1"),
            });
        }

        // Extract landing gear struts
        let mut gear_indices: BTreeMap<usize, ()> = BTreeMap::new();
        for key in props.keys() {
            if let Some(rest) = key.strip_prefix("_gear/") {
                if let Some((idx_str, _)) = rest.split_once('/') {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        gear_indices.insert(idx, ());
                    }
                }
            }
        }

        let mut gears = Vec::new();
        for idx in gear_indices.keys().copied() {
            let gear_type = get_i32(&format!("_gear/{idx}/_gear_type"), 0);
            if gear_type <= 0 {
                continue;
            }
            gears.push(AcfGear {
                index: idx,
                gear_type,
                pos_m: Vec3::new(
                    get_f32(&format!("_gear/{idx}/_gear_x"), 0.0) * FT_TO_M,
                    get_f32(&format!("_gear/{idx}/_gear_y"), -1.5) * FT_TO_M,
                    get_f32(&format!("_gear/{idx}/_gear_z"), 0.0) * FT_TO_M,
                ),
                leg_len_m: get_f32(&format!("_gear/{idx}/_leg_len"), 2.0) * FT_TO_M,
                tire_radius_m: get_f32(&format!("_gear/{idx}/_tire_radius"), 0.5) * FT_TO_M,
                lat_angle_deg: get_f32(&format!("_gear/{idx}/_latE"), 0.0),
                lon_angle_deg: get_f32(&format!("_gear/{idx}/_lonE"), 0.0),
                spring_const: get_f32(&format!("_gear/{idx}/_scon"), 4000.0),
                damping_const: get_f32(&format!("_gear/{idx}/_damp"), 450.0),
                has_brakes: get_i32(&format!("_gear/{idx}/_gear_brakes"), 0) != 0,
                steer_deg_low_speed: get_f32(&format!("_gear/{idx}/_steerdeg_lospeed"), 0.0),
            });
        }

        // Extract attached OBJ8 objects (_obja/N/_v10_att_file_stl)
        let mut obja_indices: BTreeMap<usize, ()> = BTreeMap::new();
        for key in props.keys() {
            if let Some(rest) = key.strip_prefix("_obja/") {
                if let Some((idx_str, _)) = rest.split_once('/') {
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        obja_indices.insert(idx, ());
                    }
                }
            }
        }

        let mut attached_objs = Vec::new();
        for idx in obja_indices.keys().copied() {
            let filename = get_str(&format!("_obja/{idx}/_v10_att_file_stl"));
            if filename.is_empty() {
                continue;
            }
            attached_objs.push(AcfAttachedObj {
                index: idx,
                filename,
                offset_m: Vec3::new(
                    get_f32(&format!("_obja/{idx}/_v10_att_x_acf_prt_ref"), 0.0) * FT_TO_M,
                    get_f32(&format!("_obja/{idx}/_v10_att_y_acf_prt_ref"), 0.0) * FT_TO_M,
                    get_f32(&format!("_obja/{idx}/_v10_att_z_acf_prt_ref"), 0.0) * FT_TO_M,
                ),
                phi_deg: get_f32(&format!("_obja/{idx}/_v10_att_phi_ref"), 0.0),
                the_deg: get_f32(&format!("_obja/{idx}/_v10_att_the_ref"), 0.0),
                psi_deg: get_f32(&format!("_obja/{idx}/_v10_att_psi_ref"), 0.0),
            });
        }

        let mut panel_instruments = parse_panel_section(content, "PANEL_3D_BEGIN", "PANEL_3D_END");
        if panel_instruments.is_empty() {
            panel_instruments = parse_panel_section(content, "PANEL_2D_BEGIN", "PANEL_2D_END");
        }
        let panel_uses_3d_origin = panel_instruments.iter().any(|i| i.pos_y < -20.0);

        // Extract X-Plane 10 Plane Maker custom round-gauge sweep limits (`P acf/_cus_rnd_*`).
        let mut custom_round_limits = HashMap::new();
        for idx in 0u8..50 {
            if get_i32(&format!("acf/_cus_rnd_use/{idx}"), 0) != 0 {
                let lo_val = get_f32(&format!("acf/_cus_rnd_lo_val/{idx}"), 0.0);
                let hi_val = get_f32(&format!("acf/_cus_rnd_hi_val/{idx}"), 1.0);
                let lo_ang_deg = get_f32(&format!("acf/_cus_rnd_lo_ang/{idx}"), -120.0);
                let hi_ang_deg = get_f32(&format!("acf/_cus_rnd_hi_ang/{idx}"), 120.0);
                if (hi_ang_deg - lo_ang_deg).abs() > 0.5 {
                    custom_round_limits.insert(
                        idx,
                        CustomGaugeLimit {
                            lo_val,
                            hi_val,
                            lo_ang_deg,
                            hi_ang_deg,
                        },
                    );
                }
            }
        }

        Ok(Self {
            version,
            name,
            description,
            empty_mass_kg,
            max_mass_kg,
            fuel_max_kg,
            cg_m,
            pilot_eye_m,
            num_engines,
            engine_kind,
            max_power_watts,
            max_thrust_lbf,
            max_reverse_ratio,
            has_retract_gear,
            is_helicopter,
            has_afterburner,
            has_vtol,
            is_seaplane,
            is_glider,
            design_prop_rpm,
            vne_kts,
            vfe_kts,
            vso_kts,
            mmo,
            engine_specs,
            fuel_tanks,
            wings,
            gears,
            attached_objs,
            panel_instruments,
            panel_uses_3d_origin,
            custom_round_limits,
            properties: props,
        })
    }
}

fn parse_panel_section(
    content: &str,
    begin_marker: &str,
    end_marker: &str,
) -> Vec<AcfPanelInstrument> {
    let mut in_section = false;
    let mut instruments = Vec::new();
    let mut current: Option<AcfPanelInstrument> = None;

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed == begin_marker {
            in_section = true;
            continue;
        }
        if trimmed == end_marker {
            if let Some(inst) = current.take() {
                instruments.push(inst);
            }
            break;
        }
        if !in_section || trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let mut parts = trimmed.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };

        // Group / property keywords inside a panel block
        match first {
            "GROUP" | "END_GROUP" | "GROUP_OPEN" | "LOCKED" | "LIGHT_MODE" | "LIGHT_RHEOSTAT"
            | "BUS_SRC" | "PERIOD_WIDTH" | "LED_ROWS" | "CLIP" | "NO_CLIP" | "OFFSET"
            | "ROTATE" | "SWEEP" | "STEP" | "CLICK_RADIUS" | "CURSOR" | "TOOLTIP" | "COMMAND"
            | "WRAP" | "CLAMP" | "MOMENTARY" | "SPRING" => {
                continue;
            }
            "DIGITS" => {
                if let Some(inst) = current.as_mut() {
                    if let Some(ds) = parts.next() {
                        if let Ok(d) = ds.parse::<u8>() {
                            inst.digits = d.clamp(1, 8);
                        }
                    }
                }
                continue;
            }
            "DECIMALS" => {
                if let Some(inst) = current.as_mut() {
                    if let Some(ds) = parts.next() {
                        if let Ok(d) = ds.parse::<u8>() {
                            inst.decimals = d.min(4);
                        }
                    }
                }
                continue;
            }
            "KEY_FRAME" => {
                if let Some(inst) = current.as_mut() {
                    if let (Some(vs), Some(os)) = (parts.next(), parts.next()) {
                        if let (Ok(v), Ok(o)) = (vs.parse::<f32>(), os.parse::<f32>()) {
                            inst.keyframes.push((v, o));
                        }
                    }
                }
                continue;
            }
            "SHOW_EQUAL" | "SHOW_NOT_EQUAL" | "SHOW_LESS" | "SHOW_GREATER" => {
                if let Some(inst) = current.as_mut() {
                    if let (Some(vs), Some(dr)) = (parts.next(), parts.next()) {
                        if let Ok(value) = vs.parse::<f32>() {
                            let op = match first {
                                "SHOW_EQUAL" => PanelShowOp::Equal,
                                "SHOW_NOT_EQUAL" => PanelShowOp::NotEqual,
                                "SHOW_LESS" => PanelShowOp::Less,
                                _ => PanelShowOp::Greater,
                            };
                            inst.show_conditions.push(PanelShowCondition {
                                op,
                                value,
                                dataref: dr.to_string(),
                            });
                        }
                    }
                }
                continue;
            }
            "POS" => {
                if let Some(inst) = current.as_mut() {
                    if let (Some(xs), Some(ys)) = (parts.next(), parts.next()) {
                        if let (Ok(x), Ok(y)) = (xs.parse::<f32>(), ys.parse::<f32>()) {
                            inst.pos_x = x;
                            inst.pos_y = y;
                        }
                    }
                }
                continue;
            }
            "SIZE" => {
                if let Some(inst) = current.as_mut() {
                    if let Some(ss) = parts.next() {
                        if let Ok(s) = ss.parse::<f32>() {
                            inst.size = s.clamp(0.1, 4.0);
                        }
                    }
                }
                continue;
            }
            "IMAGE" => {
                if let Some(inst) = current.as_mut() {
                    if let Some(img) = parts.next() {
                        inst.image = img.to_string();
                    }
                }
                continue;
            }
            "DATAREF" => {
                if let Some(inst) = current.as_mut() {
                    if let Some(dr) = parts.next() {
                        inst.dataref = dr.to_string();
                    }
                }
                continue;
            }
            _ => {}
        }

        // Otherwise this is a new instrument header: `<kind> <name>`
        if let Some(second) = parts.next() {
            // Skip all-uppercase unknown directives (real instrument kinds contain lowercase or underscores)
            if first.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                continue;
            }
            if let Some(prev) = current.take() {
                instruments.push(prev);
            }
            current = Some(AcfPanelInstrument {
                kind: first.to_string(),
                name: second.to_string(),
                image: String::new(),
                pos_x: 0.0,
                pos_y: 0.0,
                size: 1.0,
                dataref: String::new(),
                digits: 3,
                decimals: 0,
                keyframes: Vec::new(),
                show_conditions: Vec::new(),
            });
        }
    }

    instruments
}
