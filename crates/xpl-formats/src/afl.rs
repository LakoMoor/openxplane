use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AflError {
    #[error("failed to read airfoil file: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid airfoil header or missing polar table")]
    InvalidFormat,
}

#[derive(Debug, Clone, Copy)]
pub struct AirfoilSample {
    pub alpha_deg: f32,
    pub cl: f32,
    pub cd: f32,
    pub cm: f32,
}

#[derive(Debug, Clone)]
pub struct Airfoil {
    pub name: String,
    pub version: u32,
    pub reynolds_millions: f32,
    pub thickness_ratio: f32,
    pub table: Vec<AirfoilSample>,
}

impl Airfoil {
    pub fn from_file(path: &Path) -> Result<Self, AflError> {
        let content = fs::read_to_string(path)?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();
        Self::parse(&name, &content)
    }

    pub fn parse(name: &str, content: &str) -> Result<Self, AflError> {
        let mut lines = content.lines().map(str::trim);
        let _endian = lines.next().ok_or(AflError::InvalidFormat)?;
        let version_line = lines.next().ok_or(AflError::InvalidFormat)?;
        let version = version_line
            .split_whitespace()
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(900);

        let mut reynolds_millions = 3.0;
        let mut thickness_ratio = 0.12;
        let mut in_table = false;
        let mut table = Vec::with_capacity(721);

        for line in lines {
            if line.is_empty() {
                continue;
            }
            if !in_table {
                if line.starts_with("alpha") {
                    in_table = true;
                    continue;
                }
                // Header parameter line typically has 20+ floats: Re thickness ...
                let nums: Vec<f32> = line
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() >= 10 {
                    reynolds_millions = nums[0];
                    thickness_ratio = nums[1];
                }
                continue;
            }

            let mut parts = line.split_whitespace();
            let (Some(a), Some(cl), Some(cd), Some(cm)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            if let (Ok(alpha_deg), Ok(cl), Ok(cd), Ok(cm)) = (
                a.parse::<f32>(),
                cl.parse::<f32>(),
                cd.parse::<f32>(),
                cm.parse::<f32>(),
            ) {
                table.push(AirfoilSample {
                    alpha_deg,
                    cl,
                    cd,
                    cm,
                });
            }
        }

        if table.is_empty() {
            return Err(AflError::InvalidFormat);
        }

        table.sort_by(|a, b| {
            a.alpha_deg
                .partial_cmp(&b.alpha_deg)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(Self {
            name: name.to_string(),
            version,
            reynolds_millions,
            thickness_ratio,
            table,
        })
    }

    /// Fallback flat-plate / NACA-like symmetrical airfoil if an .afl file cannot be found.
    pub fn default_symmetric() -> Self {
        let mut table = Vec::with_capacity(361);
        for deg in -180_i32..=180 {
            let a = (deg as f32).to_radians();
            let cl = if deg.abs() <= 15 {
                (2.0 * std::f32::consts::PI * a).clamp(-1.3, 1.3)
            } else {
                1.1 * (2.0 * a).sin()
            };
            let cd = 0.012 + 1.8 * a.sin().powi(2);
            table.push(AirfoilSample {
                alpha_deg: deg as f32,
                cl,
                cd,
                cm: 0.0,
            });
        }
        Self {
            name: "default_symmetric".to_string(),
            version: 900,
            reynolds_millions: 3.0,
            thickness_ratio: 0.12,
            table,
        }
    }

    /// Linearly interpolate (Cl, Cd, Cm) for a given angle of attack in degrees.
    pub fn sample(&self, alpha_deg: f32) -> (f32, f32, f32) {
        let mut a = alpha_deg;
        while a > 180.0 {
            a -= 360.0;
        }
        while a < -180.0 {
            a += 360.0;
        }

        let first = self.table[0];
        if a <= first.alpha_deg {
            return (first.cl, first.cd, first.cm);
        }
        let last = self.table[self.table.len() - 1];
        if a >= last.alpha_deg {
            return (last.cl, last.cd, last.cm);
        }

        let idx = self
            .table
            .partition_point(|s| s.alpha_deg < a)
            .clamp(1, self.table.len() - 1);
        let lo = self.table[idx - 1];
        let hi = self.table[idx];
        let span = (hi.alpha_deg - lo.alpha_deg).max(1e-6);
        let t = ((a - lo.alpha_deg) / span).clamp(0.0, 1.0);

        let cl = lo.cl + (hi.cl - lo.cl) * t;
        let cd = lo.cd + (hi.cd - lo.cd) * t;
        let cm = lo.cm + (hi.cm - lo.cm) * t;
        (cl, cd, cm)
    }
}
