//! Clean-room parser & DataRef trigger evaluator for X-Plane 11 FMOD `.snd`
//! sound attachment files (`ACF_SOUNDS 1000`) and `GUIDs.txt`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SndError {
    #[error("failed to read .snd file: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundCondOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

#[derive(Debug, Clone)]
pub struct SoundCondition {
    pub dataref: String,
    pub op: SoundCondOp,
    pub value: f32,
    pub is_delta: bool,
    pub is_abs_delta: bool,
}

impl SoundCondition {
    /// Parse a single X-Plane `.snd` condition expression, e.g.:
    /// - `sim/operation/sound/inside_ratio[0] < 0.7`
    /// - `DELTA=sim/cockpit2/switches/landing_lights_on != 0`
    /// - `ABS_DELTA=laminar/B738/switches/strobe_pos > 0.5`
    pub fn parse(expr: &str) -> Option<Self> {
        let mut s = expr.trim();
        let mut is_delta = false;
        let mut is_abs_delta = false;
        if let Some(rest) = s.strip_prefix("ABS_DELTA=") {
            is_abs_delta = true;
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("DELTA=") {
            is_delta = true;
            s = rest.trim();
        }
        let ops: [(&str, SoundCondOp); 6] = [
            ("<=", SoundCondOp::Le),
            (">=", SoundCondOp::Ge),
            ("!=", SoundCondOp::Ne),
            ("==", SoundCondOp::Eq),
            ("<", SoundCondOp::Lt),
            (">", SoundCondOp::Gt),
        ];
        for (sym, op) in ops {
            if let Some(idx) = s.find(sym) {
                let lhs = s[..idx].trim();
                let rhs = s[idx + sym.len()..].trim();
                if lhs.is_empty() {
                    return None;
                }
                let val = rhs.parse::<f32>().ok()?;
                return Some(Self {
                    dataref: lhs.to_string(),
                    op,
                    value: val,
                    is_delta,
                    is_abs_delta,
                });
            }
        }
        None
    }

    pub fn evaluate(&self, current_val: f32, prev_val: f32) -> bool {
        let lhs = if self.is_abs_delta {
            (current_val - prev_val).abs()
        } else if self.is_delta {
            current_val - prev_val
        } else {
            current_val
        };
        match self.op {
            SoundCondOp::Lt => lhs < self.value,
            SoundCondOp::Le => lhs <= self.value,
            SoundCondOp::Gt => lhs > self.value,
            SoundCondOp::Ge => lhs >= self.value,
            SoundCondOp::Eq => (lhs - self.value).abs() < 1e-4,
            SoundCondOp::Ne => (lhs - self.value).abs() >= 1e-4,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SoundSpace {
    pub index: u32,
    pub blend_depth: f32,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
}

#[derive(Debug, Clone, Default)]
pub struct SoundAttachment {
    pub event_name: Option<String>,
    pub snapshot_name: Option<String>,
    pub veh_part: Option<String>,
    pub veh_xyz: Option<[f32; 3]>,
    pub start_conds: Vec<SoundCondition>,
    pub end_conds: Vec<SoundCondition>,
    pub auto_end_from_start: bool,
    pub param_dref_idx: Option<usize>,
}

impl SoundAttachment {
    /// Evaluate all `EVENT_START_COND` rules (logical AND) using a DataRef value lookup
    /// returning `(current, previous)`.
    pub fn should_start<F>(&self, mut lookup: F) -> bool
    where
        F: FnMut(&str) -> (f32, f32),
    {
        if self.start_conds.is_empty() {
            return false;
        }
        self.start_conds.iter().all(|c| {
            let (cur, prev) = lookup(&c.dataref);
            c.evaluate(cur, prev)
        })
    }

    /// Evaluate `EVENT_END_COND` rules (or negated start conditions if `auto_end_from_start`).
    pub fn should_end<F>(&self, mut lookup: F) -> bool
    where
        F: FnMut(&str) -> (f32, f32),
    {
        if self.auto_end_from_start && !self.start_conds.is_empty() {
            return !self.should_start(&mut lookup);
        }
        if self.end_conds.is_empty() {
            return false;
        }
        self.end_conds.iter().all(|c| {
            let (cur, prev) = lookup(&c.dataref);
            c.evaluate(cur, prev)
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct SndFile {
    pub version: u32,
    pub disable_legacy_alerts: bool,
    pub required_banks: Vec<String>,
    pub sound_spaces: Vec<SoundSpace>,
    pub attachments: Vec<SoundAttachment>,
    pub event_guids: HashMap<String, String>,
}

/// Discover `<aircraft_dir>/fmod/<acf_stem>.snd` (or any `.snd` in `<aircraft_dir>/fmod/`).
pub fn discover_aircraft_snd(aircraft_dir: &Path, acf_stem: &str) -> Option<PathBuf> {
    let fmod_dir = aircraft_dir.join("fmod");
    if !fmod_dir.is_dir() {
        return None;
    }
    let exact = fmod_dir.join(format!("{acf_stem}.snd"));
    if exact.is_file() {
        return Some(exact);
    }
    let entries = fs::read_dir(&fmod_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("snd") {
            return Some(p);
        }
    }
    None
}

/// Parse an FMOD `GUIDs.txt` file mapping `event:/...` or `snapshot:/...` paths to GUIDs.
pub fn parse_fmod_guids(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(raw) = fs::read(path) else {
        return map;
    };
    let text = String::from_utf8_lossy(&raw);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        if let (Some(guid), Some(name)) = (parts.next(), parts.next()) {
            let name = name.trim();
            if guid.starts_with('{') && !name.is_empty() {
                map.insert(name.to_string(), guid.to_string());
            }
        }
    }
    map
}

/// Parse an X-Plane 11 FMOD `.snd` file (`ACF_SOUNDS 1000`).
pub fn parse_snd_file(path: &Path) -> Result<SndFile, SndError> {
    let raw = fs::read(path)?;
    let text = String::from_utf8_lossy(&raw).replace('\r', "\n");
    let mut snd = parse_snd_str(&text);
    if let Some(dir) = path.parent() {
        let guids_path = dir.join("GUIDs.txt");
        if guids_path.is_file() {
            snd.event_guids = parse_fmod_guids(&guids_path);
        }
    }
    Ok(snd)
}

/// Parse `.snd` text content directly.
pub fn parse_snd_str(text: &str) -> SndFile {
    let mut out = SndFile::default();
    let mut in_space = false;
    let mut cur_space = SoundSpace {
        index: 0,
        blend_depth: 0.0,
        aabb_min: [0.0; 3],
        aabb_max: [0.0; 3],
    };
    let mut in_attach = false;
    let mut cur_attach = SoundAttachment::default();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if out.version == 0 && line.chars().all(|c| c.is_ascii_digit()) {
            out.version = line.parse().unwrap_or(1000);
            continue;
        }
        if line == "DISABLE_LEGACY_ALERT_SOUNDS" {
            out.disable_legacy_alerts = true;
            continue;
        }
        if let Some(bank) = line.strip_prefix("REQUIRES_BANK") {
            let b = bank.trim();
            if !b.is_empty() {
                out.required_banks.push(b.to_string());
            }
            continue;
        }
        if line == "BEGIN_SOUND_SPACE" {
            in_space = true;
            cur_space = SoundSpace {
                index: 0,
                blend_depth: 0.0,
                aabb_min: [0.0; 3],
                aabb_max: [0.0; 3],
            };
            continue;
        }
        if line == "END_SOUND_SPACE" && in_space {
            out.sound_spaces.push(cur_space.clone());
            in_space = false;
            continue;
        }
        if in_space {
            if let Some(rest) = line.strip_prefix("SOUND_INDEX") {
                cur_space.index = rest.trim().parse().unwrap_or(0);
            } else if let Some(rest) = line.strip_prefix("BLEND_DEPTH") {
                cur_space.blend_depth = rest.trim().parse().unwrap_or(0.0);
            } else if let Some(rest) = line.strip_prefix("AABB") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse().ok())
                    .collect();
                if nums.len() >= 6 {
                    cur_space.aabb_min = [nums[0], nums[1], nums[2]];
                    cur_space.aabb_max = [nums[3], nums[4], nums[5]];
                }
            }
            continue;
        }
        if line == "BEGIN_SOUND_ATTACHMENT" {
            in_attach = true;
            cur_attach = SoundAttachment::default();
            continue;
        }
        if line == "END_SOUND_ATTACHMENT" && in_attach {
            out.attachments.push(cur_attach.clone());
            in_attach = false;
            continue;
        }
        if in_attach {
            if let Some(rest) = line.strip_prefix("EVENT_NAME") {
                cur_attach.event_name = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("SNAPSHOT_NAME") {
                cur_attach.snapshot_name = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("VEH_PART") {
                cur_attach.veh_part = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("VEH_XYZ") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse().ok())
                    .collect();
                if nums.len() >= 3 {
                    cur_attach.veh_xyz = Some([nums[0], nums[1], nums[2]]);
                }
            } else if let Some(rest) = line.strip_prefix("EVENT_START_COND") {
                if let Some(cond) = SoundCondition::parse(rest) {
                    cur_attach.start_conds.push(cond);
                }
            } else if let Some(rest) = line.strip_prefix("EVENT_END_COND") {
                if let Some(cond) = SoundCondition::parse(rest) {
                    cur_attach.end_conds.push(cond);
                }
            } else if line == "EVENT_AUTO_END_FROM_START_COND" {
                cur_attach.auto_end_from_start = true;
            } else if let Some(rest) = line.strip_prefix("PARAM_DREF_IDX") {
                cur_attach.param_dref_idx = rest.trim().parse().ok();
            }
        }
    }

    out
}
