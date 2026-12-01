use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum NavDatError {
    #[error("failed to read earth_nav.dat: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavaidKind {
    Ndb,
    Vor,
    IlsLoc,
    Glideslope,
    Dme,
}

impl NavaidKind {
    pub fn label(self) -> &'static str {
        match self {
            NavaidKind::Ndb => "NDB",
            NavaidKind::Vor => "VOR",
            NavaidKind::IlsLoc => "ILS",
            NavaidKind::Glideslope => "GS",
            NavaidKind::Dme => "DME",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Navaid {
    pub kind: NavaidKind,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub elev_ft: f32,
    pub freq_mhz: f32,
    pub range_nm: f32,
    pub ident: String,
    pub name: String,
    pub distance_nm: f32,
    pub bearing_deg: f32,
}

/// Stream-parse X-Plane `earth_nav.dat` (v810) and return up to `limit` navaids
/// within `radius_nm` of `(lat_deg, lon_deg)`, sorted by distance.
pub fn find_nearby_navaids(
    nav_dat_path: &Path,
    lat_deg: f64,
    lon_deg: f64,
    radius_nm: f32,
    limit: usize,
) -> Result<Vec<Navaid>, NavDatError> {
    let file = File::open(nav_dat_path)?;
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let mut found = Vec::new();
    let max_deg_box = (radius_nm as f64) / 45.0;
    let mut buf = Vec::with_capacity(256);

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let toks: Vec<&str> = trimmed.split_whitespace().collect();
        if toks.len() < 9 {
            continue;
        }
        let kind = match toks[0] {
            "2" => NavaidKind::Ndb,
            "3" => NavaidKind::Vor,
            "4" | "5" => NavaidKind::IlsLoc,
            "6" => NavaidKind::Glideslope,
            "12" | "13" => NavaidKind::Dme,
            _ => continue,
        };
        let (Ok(lat), Ok(lon)) = (toks[1].parse::<f64>(), toks[2].parse::<f64>()) else {
            continue;
        };
        if (lat - lat_deg).abs() > max_deg_box || (lon - lon_deg).abs() > max_deg_box * 2.0 {
            continue;
        }

        let (dist_nm, brg_deg) = haversine_nm_bearing(lat_deg, lon_deg, lat, lon);
        if dist_nm > radius_nm {
            continue;
        }

        let elev_ft = toks[3].parse::<f32>().unwrap_or(0.0);
        let raw_freq = toks[4].parse::<f32>().unwrap_or(0.0);
        let freq_mhz = match kind {
            NavaidKind::Ndb => raw_freq, // kHz for NDB
            _ => raw_freq / 100.0,       // MHz (e.g., 11680 -> 116.80)
        };
        let range_nm = toks[5].parse::<f32>().unwrap_or(25.0);
        let ident = toks[7].to_string();
        let name = toks[8..].join(" ");

        found.push(Navaid {
            kind,
            lat_deg: lat,
            lon_deg: lon,
            elev_ft,
            freq_mhz,
            range_nm,
            ident,
            name,
            distance_nm: dist_nm,
            bearing_deg: brg_deg,
        });
    }

    found.sort_by(|a, b| {
        a.distance_nm
            .partial_cmp(&b.distance_nm)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    found.truncate(limit);
    Ok(found)
}

pub fn haversine_nm_bearing(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> (f32, f32) {
    let r_nm = 3440.065_f64;
    let p1 = lat1.to_radians();
    let p2 = lat2.to_radians();
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();

    let a = (dp * 0.5).sin().powi(2) + p1.cos() * p2.cos() * (dl * 0.5).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    let dist_nm = (r_nm * c) as f32;

    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    let brg = ((y.atan2(x).to_degrees() + 360.0) % 360.0) as f32;
    (dist_nm, brg)
}
