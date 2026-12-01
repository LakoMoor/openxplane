use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Virtual-to-physical asset resolver built from X-Plane 10 `library.txt` files
/// across `Custom Scenery/` and `Resources/default scenery/`.
#[derive(Debug, Default, Clone)]
pub struct SceneryLibrary {
    /// Lowercased virtual path (e.g. `lib/airport/ramp_equipment/gpu_1.obj`) -> physical file path
    entries: HashMap<String, PathBuf>,
}

impl SceneryLibrary {
    pub fn load(xplane_dir: &Path) -> Self {
        let mut lib = Self::default();

        // 1. Custom Scenery packs (higher priority first; first insert wins)
        let custom_dir = xplane_dir.join("Custom Scenery");
        if let Ok(entries) = fs::read_dir(&custom_dir) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for dir in dirs {
                lib.ingest_pack(&dir);
            }
        }

        // 2. Default X-Plane scenery libraries
        let default_dir = xplane_dir.join("Resources/default scenery");
        if let Ok(entries) = fs::read_dir(&default_dir) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            for dir in dirs {
                lib.ingest_pack(&dir);
            }
        }

        lib
    }

    pub fn ingest_pack(&mut self, pack_dir: &Path) {
        let lib_file = pack_dir.join("library.txt");
        let Ok(content) = fs::read_to_string(&lib_file) else {
            return;
        };

        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split_whitespace();
            let Some(cmd) = parts.next() else { continue };
            let (vpath, rpath) = match cmd {
                "EXPORT" | "EXPORT_EXCLUDE" | "EXPORT_EXTEND" | "EXPORT_BACKUP" => {
                    let (Some(v), Some(r)) = (parts.next(), parts.next()) else {
                        continue;
                    };
                    (v, r)
                }
                "EXPORT_RATIO" => {
                    let (Some(_ratio), Some(v), Some(r)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    (v, r)
                }
                _ => continue,
            };

            let key = normalize_vpath(vpath);
            if self.entries.contains_key(&key) {
                continue;
            }
            let normalized_rel = rpath.replace('\\', "/").replace(':', "/");
            let physical = pack_dir.join(&normalized_rel);
            if physical.is_file() {
                self.entries.insert(key, physical);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolve a DSF `OBJT` virtual path to a physical `.obj` file on disk.
    /// Checks relative to `pack_dir` first (for local custom scenery objects),
    /// then falls back to the global `library.txt` table.
    pub fn resolve(&self, virtual_path: &str, pack_dir: Option<&Path>) -> Option<PathBuf> {
        let clean = virtual_path.replace('\\', "/").replace(':', "/");
        if let Some(dir) = pack_dir {
            let local = dir.join(&clean);
            if local.is_file() {
                return Some(local);
            }
        }
        let key = normalize_vpath(&clean);
        self.entries.get(&key).cloned()
    }
}

fn normalize_vpath(p: &str) -> String {
    p.trim()
        .replace('\\', "/")
        .replace(':', "/")
        .to_ascii_lowercase()
}
