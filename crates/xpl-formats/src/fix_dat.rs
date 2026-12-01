use crate::nav_dat::haversine_nm_bearing;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FixDatError {
    #[error("failed to read earth_fix.dat: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct NavFix {
    pub ident: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub distance_nm: f32,
    pub bearing_deg: f32,
}

/// Stream `Resources/default data/earth_fix.dat` (X-Plane 600 format) and return up to `limit`
/// nearest IFR waypoints/fixes within `radius_nm` of `(lat_deg, lon_deg)`.
pub fn find_nearby_fixes(
    path: &Path,
    lat_deg: f64,
    lon_deg: f64,
    radius_nm: f32,
    limit: usize,
) -> Result<Vec<NavFix>, FixDatError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut buf = Vec::with_capacity(128);
    let mut out = Vec::new();
    let lat_margin = (radius_nm as f64) / 60.0 + 0.1;
    let lon_margin = lat_margin / lat_deg.to_radians().cos().abs().max(0.2);

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "I" || trimmed == "A" || trimmed == "99" {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(lat_s) = parts.next() else { continue };
        let Some(lon_s) = parts.next() else { continue };
        let Some(ident) = parts.next() else { continue };
        let (Ok(lat), Ok(lon)) = (lat_s.parse::<f64>(), lon_s.parse::<f64>()) else {
            continue;
        };
        if (lat - lat_deg).abs() > lat_margin || (lon - lon_deg).abs() > lon_margin {
            continue;
        }
        let (dist_nm, brg_deg) = haversine_nm_bearing(lat_deg, lon_deg, lat, lon);
        if dist_nm <= radius_nm {
            out.push(NavFix {
                ident: ident.to_string(),
                lat_deg: lat,
                lon_deg: lon,
                distance_nm: dist_nm,
                bearing_deg: brg_deg,
            });
        }
    }

    out.sort_by(|a, b| {
        a.distance_nm
            .partial_cmp(&b.distance_nm)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.truncate(limit);
    Ok(out)
}
