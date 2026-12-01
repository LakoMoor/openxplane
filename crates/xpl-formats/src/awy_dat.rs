use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AwyDatError {
    #[error("failed to read earth_awy.dat: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct AirwaySegment {
    pub fix_a: String,
    pub lat_a: f64,
    pub lon_a: f64,
    pub fix_b: String,
    pub lat_b: f64,
    pub lon_b: f64,
    pub high_alt: bool,
    pub base_fl: u32,
    pub top_fl: u32,
    pub airway_name: String,
}

/// Stream `Resources/default data/earth_awy.dat` (X-Plane 640 format) and return airway
/// segments connected to `fix_ident` (case-insensitive), up to `limit`.
pub fn find_airways_for_fix(
    path: &Path,
    fix_ident: &str,
    limit: usize,
) -> Result<Vec<AirwaySegment>, AwyDatError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut buf = Vec::with_capacity(160);
    let mut out = Vec::new();
    let needle = fix_ident.trim().to_ascii_uppercase();
    if needle.is_empty() {
        return Ok(out);
    }

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 10 {
            continue;
        }
        if !parts[0].eq_ignore_ascii_case(&needle) && !parts[3].eq_ignore_ascii_case(&needle) {
            continue;
        }
        let (Ok(lat_a), Ok(lon_a), Ok(lat_b), Ok(lon_b)) = (
            parts[1].parse::<f64>(),
            parts[2].parse::<f64>(),
            parts[4].parse::<f64>(),
            parts[5].parse::<f64>(),
        ) else {
            continue;
        };
        let high_alt = parts[6] == "2";
        let base_fl = parts[7].parse::<u32>().unwrap_or(0);
        let top_fl = parts[8].parse::<u32>().unwrap_or(600);
        out.push(AirwaySegment {
            fix_a: parts[0].to_string(),
            lat_a,
            lon_a,
            fix_b: parts[3].to_string(),
            lat_b,
            lon_b,
            high_alt,
            base_fl,
            top_fl,
            airway_name: parts[9].to_string(),
        });
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}
