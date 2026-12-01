//! OpenXPlane profile configuration (`openxplane.toml`), `scenery_packs.ini` mod catalog,
//! and per-aircraft `liveries/` discovery (openOMSI-style launcher & profile management).

use std::fs;
use std::path::{Path, PathBuf};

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
}

impl Default for UserProfile {
    fn default() -> Self {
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
                _ => {}
            }
        }
        p
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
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
             mp_peer_addr = \"{}\"\n",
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
