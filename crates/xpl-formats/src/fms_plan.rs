//! Parser for X-Plane `.fms` v3 / v11 flight plans (`Output/FMS plans/*.fms`, SimBrief / Navigraph).

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FmsPlanWaypoint {
    pub wp_type: i32,
    pub ident: String,
    pub alt_ft: f32,
    pub lat_deg: f64,
    pub lon_deg: f64,
}

#[derive(Debug, Clone, Default)]
pub struct FmsPlan {
    pub version: u32,
    pub dep_icao: String,
    pub dest_icao: String,
    pub waypoints: Vec<FmsPlanWaypoint>,
}

/// Parse an X-Plane `.fms` v3 or v1100 flight plan file (e.g. exported from SimBrief / Little Navmap).
pub fn parse_fms_plan(content: &str) -> Result<FmsPlan, String> {
    let mut plan = FmsPlan::default();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line == "I" || line == "A" {
            continue;
        }
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() >= 2 && toks[1].eq_ignore_ascii_case("version") {
            plan.version = toks[0].parse::<u32>().unwrap_or(1100);
            continue;
        }
        if toks.len() >= 2 && toks[0] == "ADEP" {
            plan.dep_icao = toks[1].to_string();
            continue;
        }
        if toks.len() >= 2 && toks[0] == "ADES" {
            plan.dest_icao = toks[1].to_string();
            continue;
        }
        // Standard waypoint row:
        // v3:  `<type> <ident> <alt_ft> <lat> <lon>` (5 tokens)
        // v11: `<type> <ident> <via> <alt_ft> <lat> <lon>` (6 tokens)
        if let Ok(wp_type) = toks[0].parse::<i32>() {
            if matches!(wp_type, 1 | 2 | 3 | 11 | 28) {
                let (ident, alt_idx, lat_idx, lon_idx) = if toks.len() >= 6 {
                    (toks[1], 3, 4, 5)
                } else if toks.len() >= 5 {
                    (toks[1], 2, 3, 4)
                } else {
                    continue;
                };
                if let (Ok(alt_ft), Ok(lat_deg), Ok(lon_deg)) = (
                    toks[alt_idx].parse::<f32>(),
                    toks[lat_idx].parse::<f64>(),
                    toks[lon_idx].parse::<f64>(),
                ) {
                    plan.waypoints.push(FmsPlanWaypoint {
                        wp_type,
                        ident: ident.to_string(),
                        alt_ft,
                        lat_deg,
                        lon_deg,
                    });
                }
            }
        }
    }
    if plan.waypoints.is_empty() {
        return Err("No valid waypoints found in .fms plan".to_string());
    }
    if plan.dep_icao.is_empty() {
        plan.dep_icao = plan.waypoints.first().map(|w| w.ident.clone()).unwrap_or_default();
    }
    if plan.dest_icao.is_empty() {
        plan.dest_icao = plan.waypoints.last().map(|w| w.ident.clone()).unwrap_or_default();
    }
    Ok(plan)
}

/// Discover `.fms` flight plan files in `<xplane_dir>/Output/FMS plans/`.
pub fn discover_fms_plans(xplane_dir: &Path) -> Vec<PathBuf> {
    let dir = xplane_dir.join("Output/FMS plans");
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("fms"))
        })
        .collect();
    out.sort();
    out
}
