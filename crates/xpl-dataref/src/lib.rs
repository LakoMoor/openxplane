use std::collections::HashMap;

/// Central X-Plane DataRef registry.
///
/// Stores live simulation variables under canonical X-Plane paths
/// (e.g., `sim/flightmodel2/engines/prop_rotation_angle_deg[0]`,
/// `sim/flightmodel2/wing/aileron1_deg[0]`, `sim/cockpit2/controls/yoke_pitch_ratio`).
#[derive(Debug, Default, Clone)]
pub struct DataRefStore {
    values: HashMap<String, f32>,
}

impl DataRefStore {
    pub fn new() -> Self {
        Self {
            values: HashMap::with_capacity(256),
        }
    }

    pub fn set(&mut self, name: &str, value: f32) {
        if let Some(slot) = self.values.get_mut(name) {
            *slot = value;
        } else {
            self.values.insert(name.to_string(), value);
        }
    }

    pub fn get(&self, name: &str) -> f32 {
        if let Some(&v) = self.values.get(name) {
            return v;
        }
        // Fallback: if OBJ8 asks for `foo[0]` and we stored `foo` (or vice versa)
        if let Some(base) = name.strip_suffix("[0]") {
            if let Some(&v) = self.values.get(base) {
                return v;
            }
        }
        0.0
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, f32)> {
        self.values.iter().map(|(k, v)| (k.as_str(), *v))
    }
}
