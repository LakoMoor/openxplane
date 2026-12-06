use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Parsed specification of a named X-Plane 10/11 light from `Resources/bitmaps/world/lites/lights.txt`.
#[derive(Debug, Clone)]
pub struct LightSpec {
    pub name: String,
    pub kind: String,
    pub color: [f32; 4],
    pub size: f32,
    pub freq_hz: f32,
    pub phase: f32,
}

/// Catalog of all named X-Plane light definitions (`BILLBOARD_HW`, `BILLBOARD_SW`, `SPILL_HW_DIR`, etc.).
#[derive(Debug, Clone, Default)]
pub struct LightsCatalog {
    pub specs: HashMap<String, LightSpec>,
}

impl LightsCatalog {
    /// Load `Resources/bitmaps/world/lites/lights.txt` from an X-Plane installation directory.
    pub fn load_from_xplane(xplane_dir: &Path) -> Self {
        let path = xplane_dir.join("Resources/bitmaps/world/lites/lights.txt");
        let Ok(raw) = fs::read(&path) else {
            return Self::default();
        };
        Self::parse(&String::from_utf8_lossy(&raw))
    }

    pub fn parse(content: &str) -> Self {
        let mut specs = HashMap::new();
        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.len() < 7 {
                continue;
            }
            let kind = toks[0];
            if !matches!(
                kind,
                "BILLBOARD_HW" | "BILLBOARD_SW" | "CONE_HW" | "CONE_SW" | "SPILL_HW_DIR" | "SPILL_HW_FLA" | "SPILL_SW"
            ) {
                continue;
            }
            let name = toks[1].to_string();
            let p = |i: usize, def: f32| {
                toks.get(i)
                    .and_then(|s| s.parse::<f32>().ok())
                    .unwrap_or(def)
            };
            let r = p(2, 1.0).clamp(0.0, 2.0);
            let g = p(3, 1.0).clamp(0.0, 2.0);
            let b = p(4, 1.0).clamp(0.0, 2.0);
            let a = p(5, 1.0).clamp(0.0, 1.0);
            let size = p(6, 1.0).clamp(0.05, 12.0);
            let freq_hz = p(14, 0.0);
            let phase = p(15, 0.0);
            specs.entry(name.clone()).or_insert(LightSpec {
                name,
                kind: kind.to_string(),
                color: [r, g, b, a],
                size,
                freq_hz,
                phase,
            });
        }
        Self { specs }
    }

    pub fn get(&self, name: &str) -> Option<&LightSpec> {
        self.specs.get(name)
    }

    pub fn len(&self) -> usize {
        self.specs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }
}
