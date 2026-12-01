use std::fs;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SceneryDefError {
    #[error("failed to read scenery definition: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct FacadeDef {
    pub texture: Option<String>,
    pub texture_lit: Option<String>,
    pub floors_min: u32,
    pub floors_max: u32,
}

impl FacadeDef {
    pub fn from_file(path: &Path) -> Result<Self, SceneryDefError> {
        let raw = fs::read(path)?;
        let text = String::from_utf8_lossy(&raw).replace('\r', "\n");
        Ok(Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let mut texture = None;
        let mut texture_lit = None;
        let mut floors_min = 1;
        let mut floors_max = 4;
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let mut parts = t.split_whitespace();
            let Some(cmd) = parts.next() else { continue };
            match cmd {
                "TEXTURE" | "SHADER_WALL" => {
                    if texture.is_none() {
                        if let Some(p) = parts.next() {
                            texture = Some(p.to_string());
                        }
                    }
                }
                "TEXTURE_LIT" => {
                    if let Some(p) = parts.next() {
                        texture_lit = Some(p.to_string());
                    }
                }
                "FLOORS_MIN" => {
                    if let Some(v) = parts.next().and_then(|s| s.parse::<u32>().ok()) {
                        floors_min = v.max(1);
                    }
                }
                "FLOORS_MAX" => {
                    if let Some(v) = parts.next().and_then(|s| s.parse::<u32>().ok()) {
                        floors_max = v.max(1);
                    }
                }
                _ => {}
            }
        }
        Self {
            texture,
            texture_lit,
            floors_min,
            floors_max,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ForestTreeSpec {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub height_min_m: f32,
    pub height_max_m: f32,
    pub width_ratio: f32,
}

#[derive(Debug, Clone)]
pub struct ForestDef {
    pub texture: Option<String>,
    pub spacing_m: f32,
    pub trees: Vec<ForestTreeSpec>,
}

impl ForestDef {
    pub fn from_file(path: &Path) -> Result<Self, SceneryDefError> {
        let raw = fs::read(path)?;
        let text = String::from_utf8_lossy(&raw).replace('\r', "\n");
        Ok(Self::parse(&text))
    }

    pub fn parse(text: &str) -> Self {
        let mut texture = None;
        let mut scale_x = 1024.0_f32;
        let mut scale_y = 1024.0_f32;
        let mut spacing_m = 18.0_f32;
        let mut trees = Vec::new();

        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            match parts[0] {
                "TEXTURE" if parts.len() >= 2 => {
                    texture = Some(parts[1].to_string());
                }
                "SCALE_X" if parts.len() >= 2 => {
                    if let Ok(v) = parts[1].parse::<f32>() {
                        scale_x = v.max(1.0);
                    }
                }
                "SCALE_Y" if parts.len() >= 2 => {
                    if let Ok(v) = parts[1].parse::<f32>() {
                        scale_y = v.max(1.0);
                    }
                }
                "SPACING" if parts.len() >= 2 => {
                    if let Ok(v) = parts[1].parse::<f32>() {
                        spacing_m = v.clamp(8.0, 60.0);
                    }
                }
                "TREE" if parts.len() >= 9 => {
                    let s = parts[1].parse::<f32>().unwrap_or(0.0);
                    let t_y = parts[2].parse::<f32>().unwrap_or(0.0);
                    let w = parts[3].parse::<f32>().unwrap_or(64.0).max(1.0);
                    let h = parts[4].parse::<f32>().unwrap_or(128.0).max(1.0);
                    let h_min = parts[7].parse::<f32>().unwrap_or(10.0).max(3.0);
                    let h_max = parts[8].parse::<f32>().unwrap_or(18.0).max(h_min);
                    // X-Plane .for UV origin is bottom-left; image top-left flips V
                    let u0 = (s / scale_x).clamp(0.0, 1.0);
                    let u1 = ((s + w) / scale_x).clamp(0.0, 1.0);
                    let v1 = (1.0 - t_y / scale_y).clamp(0.0, 1.0);
                    let v0 = (1.0 - (t_y + h) / scale_y).clamp(0.0, 1.0);
                    trees.push(ForestTreeSpec {
                        u0,
                        v0,
                        u1,
                        v1,
                        height_min_m: h_min,
                        height_max_m: h_max,
                        width_ratio: (w / h).clamp(0.35, 1.1),
                    });
                }
                _ => {}
            }
        }

        Self {
            texture,
            spacing_m,
            trees,
        }
    }
}
