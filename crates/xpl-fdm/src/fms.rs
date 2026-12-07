use glam::{Quat, Vec3};
use xpl_formats::haversine_nm_bearing;

#[derive(Debug, Clone)]
pub struct FmsWaypoint {
    pub ident: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_ft: f32,
}

#[derive(Debug, Clone, Default)]
pub struct FmsRoute {
    pub waypoints: Vec<FmsWaypoint>,
    pub active_idx: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct VnavGuidance {
    pub target_alt_ft: f32,
    /// Distance in NM from current position to Top of Descent (<= 0 means past T/D, descend now)
    pub dist_to_tod_nm: f32,
    /// Required vertical speed (fpm) to meet active waypoint altitude restriction
    pub required_vs_fpm: f32,
    pub descending: bool,
}

impl FmsRoute {
    pub fn add_waypoint(&mut self, ident: impl Into<String>, lat_deg: f64, lon_deg: f64, alt_ft: f32) {
        self.waypoints.push(FmsWaypoint {
            ident: ident.into(),
            lat_deg,
            lon_deg,
            alt_ft,
        });
    }

    pub fn clear(&mut self) {
        self.waypoints.clear();
        self.active_idx = 0;
    }

    pub fn active(&self) -> Option<&FmsWaypoint> {
        self.waypoints.get(self.active_idx)
    }

    /// Update active waypoint sequencing and return `(bearing_deg, distance_nm)` to active leg.
    pub fn update_guidance(&mut self, cur_lat: f64, cur_lon: f64) -> Option<(f32, f32)> {
        let wp = self.waypoints.get(self.active_idx)?;
        let (dist_nm, brg_deg) = haversine_nm_bearing(cur_lat, cur_lon, wp.lat_deg, wp.lon_deg);
        if dist_nm < 0.8 && self.active_idx + 1 < self.waypoints.len() {
            self.active_idx += 1;
            let next = &self.waypoints[self.active_idx];
            let (nd, nb) = haversine_nm_bearing(cur_lat, cur_lon, next.lat_deg, next.lon_deg);
            return Some((nb, nd));
        }
        Some((brg_deg, dist_nm))
    }

    /// Compute VNAV vertical guidance & Top-of-Descent (3° descent profile: ~318 ft/NM).
    pub fn compute_vnav_guidance(
        &self,
        cur_alt_ft: f32,
        dist_to_wp_nm: f32,
        gs_kts: f32,
    ) -> Option<VnavGuidance> {
        let wp = self.waypoints.get(self.active_idx)?;
        let alt_delta = wp.alt_ft - cur_alt_ft;
        let tod_needed_nm = if alt_delta < -100.0 {
            (-alt_delta) / 318.0
        } else {
            0.0
        };
        let dist_to_tod_nm = dist_to_wp_nm - tod_needed_nm;
        let eta_min = (dist_to_wp_nm / gs_kts.max(40.0)) * 60.0;
        let descending = alt_delta < -100.0 && dist_to_tod_nm <= 0.5;
        let required_vs_fpm = if alt_delta > 100.0 {
            (alt_delta / eta_min.max(0.5)).clamp(300.0, 2500.0)
        } else if descending {
            (alt_delta / eta_min.max(0.5)).clamp(-2800.0, -300.0)
        } else {
            0.0
        };
        Some(VnavGuidance {
            target_alt_ft: wp.alt_ft,
            dist_to_tod_nm,
            required_vs_fpm,
            descending,
        })
    }
}

#[derive(Debug, Clone)]
pub struct AiAircraft {
    pub callsign: String,
    pub position_m: Vec3,
    pub orientation: Quat,
    pub speed_mps: f32,
    pub orbit_center: Vec3,
    pub orbit_radius_m: f32,
    pub altitude_m: f32,
    pub phase_rad: f32,
    pub is_heavy: bool,
    /// Optional ground taxi route waypoints (local airport meters) from `apt.dat` A*
    pub taxi_waypoints: Vec<Vec3>,
    pub taxi_wp_idx: usize,
}

#[derive(Debug, Clone)]
pub struct AiTrafficSystem {
    pub enabled: bool,
    pub aircraft: Vec<AiAircraft>,
}

impl Default for AiTrafficSystem {
    fn default() -> Self {
        Self::around_airport()
    }
}

impl AiTrafficSystem {
    pub fn around_airport() -> Self {
        let specs = [
            ("UAL412", Vec3::new(400.0, 0.0, -1800.0), 2400.0, 420.0, 82.0, 0.2, true),
            ("ASA108", Vec3::new(-600.0, 0.0, 1200.0), 3200.0, 680.0, 92.0, 1.5, true),
            ("DAL291", Vec3::new(1200.0, 0.0, 400.0), 4200.0, 1100.0, 115.0, 2.9, true),
            ("SWA744", Vec3::new(-1100.0, 0.0, -900.0), 2800.0, 520.0, 88.0, 4.1, true),
            ("N518SP", Vec3::new(200.0, 0.0, 300.0), 1500.0, 260.0, 48.0, 0.9, false),
            ("FDX88", Vec3::new(800.0, 0.0, -1400.0), 5000.0, 1450.0, 128.0, 5.2, true),
        ];
        let mut aircraft = Vec::with_capacity(specs.len());
        for (cs, center, radius, alt, spd, phase, heavy) in specs {
            let mut ac = AiAircraft {
                callsign: cs.to_string(),
                position_m: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                speed_mps: spd,
                orbit_center: center,
                orbit_radius_m: radius,
                altitude_m: alt,
                phase_rad: phase,
                is_heavy: heavy,
                taxi_waypoints: Vec::new(),
                taxi_wp_idx: 0,
            };
            update_ai_pose(&mut ac);
            aircraft.push(ac);
        }
        Self {
            enabled: true,
            aircraft,
        }
    }

    /// Assign an `apt.dat` A* ground taxi route to an AI aircraft so it taxis along real airport taxiways.
    pub fn assign_ground_taxi_route(&mut self, callsign: &str, waypoints: Vec<Vec3>) {
        if waypoints.len() < 2 {
            return;
        }
        if let Some(ac) = self.aircraft.iter_mut().find(|a| a.callsign == callsign) {
            ac.position_m = waypoints[0];
            ac.taxi_waypoints = waypoints;
            ac.taxi_wp_idx = 1;
            ac.speed_mps = 8.5;
        } else {
            self.aircraft.push(AiAircraft {
                callsign: callsign.to_string(),
                position_m: waypoints[0],
                orientation: Quat::IDENTITY,
                speed_mps: 8.5,
                orbit_center: Vec3::ZERO,
                orbit_radius_m: 1500.0,
                altitude_m: 0.0,
                phase_rad: 0.0,
                is_heavy: true,
                taxi_waypoints: waypoints,
                taxi_wp_idx: 1,
            });
        }
    }

    pub fn step(&mut self, dt: f32) {
        if !self.enabled {
            return;
        }
        for ac in &mut self.aircraft {
            if ac.taxi_waypoints.len() >= 2 {
                let target = ac.taxi_waypoints[ac.taxi_wp_idx % ac.taxi_waypoints.len()];
                let delta = target - ac.position_m;
                let flat = Vec3::new(delta.x, 0.0, delta.z);
                let dist = flat.length();
                if dist < 4.0 {
                    ac.taxi_wp_idx = (ac.taxi_wp_idx + 1) % ac.taxi_waypoints.len();
                } else {
                    let dir = flat / dist;
                    ac.position_m += dir * (ac.speed_mps * dt).min(dist);
                    let heading = dir.x.atan2(-dir.z);
                    ac.orientation = Quat::from_rotation_y(-heading);
                }
                continue;
            }
            let omega = ac.speed_mps / ac.orbit_radius_m.max(200.0);
            ac.phase_rad = (ac.phase_rad + omega * dt) % std::f32::consts::TAU;
            update_ai_pose(ac);
        }
    }

    /// Evaluate TCAS (Traffic Collision Avoidance System) against all active AI aircraft.
    /// Returns the most urgent Traffic Advisory (TA < 3.0 NM) or Resolution Advisory (RA < 1.2 NM).
    pub fn evaluate_tcas(&self, own_pos: Vec3) -> Option<TcasAlert> {
        if !self.enabled {
            return None;
        }
        let mut best: Option<TcasAlert> = None;
        for ac in &self.aircraft {
            let delta = ac.position_m - own_pos;
            let horiz_nm = (delta.x * delta.x + delta.z * delta.z).sqrt() / 1852.0;
            let rel_alt_ft = delta.y / 0.3048;
            if horiz_nm < 3.0 && rel_alt_ft.abs() < 1200.0 {
                let is_ra = horiz_nm < 1.2 && rel_alt_ft.abs() < 500.0;
                let advisory = if is_ra {
                    if rel_alt_ft >= 0.0 {
                        "DESCEND! DESCEND!"
                    } else {
                        "CLIMB! CLIMB!"
                    }
                } else {
                    "TRAFFIC! TRAFFIC!"
                };
                let alert = TcasAlert {
                    callsign: ac.callsign.clone(),
                    range_nm: horiz_nm,
                    rel_alt_ft,
                    is_ra,
                    advisory: advisory.to_string(),
                };
                let replace = match &best {
                    None => true,
                    Some(prev) => (alert.is_ra && !prev.is_ra) || alert.range_nm < prev.range_nm,
                };
                if replace {
                    best = Some(alert);
                }
            }
        }
        best
    }
}

#[derive(Debug, Clone)]
pub struct TcasAlert {
    pub callsign: String,
    pub range_nm: f32,
    pub rel_alt_ft: f32,
    pub is_ra: bool,
    pub advisory: String,
}

/// 1:1 X-Plane Air-to-Air Refueling Tanker rendezvous & fuel-transfer state.
#[derive(Debug, Clone)]
pub struct AerialTankerState {
    pub position_m: Vec3,
    pub orientation: Quat,
    pub speed_mps: f32,
    pub connected: bool,
    pub fuel_transferred_kg: f32,
}

impl AerialTankerState {
    pub fn ahead_of(own_pos: Vec3, own_rot: Quat, speed_mps: f32) -> Self {
        let fwd = (own_rot * Vec3::NEG_Z).normalize_or_zero();
        Self {
            position_m: own_pos + fwd * 85.0 + Vec3::Y * 12.0,
            orientation: own_rot,
            speed_mps: speed_mps.max(90.0),
            connected: false,
            fuel_transferred_kg: 0.0,
        }
    }

    /// World position of the trailing refueling drogue basket (`24m` aft, `5.5m` below tail).
    pub fn drogue_pos(&self) -> Vec3 {
        let fwd = (self.orientation * Vec3::NEG_Z).normalize_or_zero();
        self.position_m - fwd * 24.0 - Vec3::Y * 5.5
    }

    /// Advance tanker and transfer fuel (`45 kg/s`) whenever `own_pos` is within `12m` of the drogue.
    pub fn step(&mut self, dt: f32, own_pos: Vec3, own_fuel_kg: &mut f32, fuel_max_kg: f32) -> bool {
        let fwd = (self.orientation * Vec3::NEG_Z).normalize_or_zero();
        self.position_m += fwd * (self.speed_mps * dt);
        let dist = (own_pos - self.drogue_pos()).length();
        self.connected = dist <= 12.0;
        if self.connected && *own_fuel_kg < fuel_max_kg {
            let xfer = (45.0 * dt).min(fuel_max_kg - *own_fuel_kg);
            *own_fuel_kg += xfer;
            self.fuel_transferred_kg += xfer;
        }
        self.connected
    }
}

fn update_ai_pose(ac: &mut AiAircraft) {
    let x = ac.orbit_center.x + ac.phase_rad.cos() * ac.orbit_radius_m;
    let z = ac.orbit_center.z + ac.phase_rad.sin() * ac.orbit_radius_m;
    ac.position_m = Vec3::new(x, ac.altitude_m, z);
    // Tangent direction of counter-clockwise orbit
    let tx = -ac.phase_rad.sin();
    let tz = ac.phase_rad.cos();
    let hdg_rad = tx.atan2(-tz);
    ac.orientation =
        Quat::from_rotation_y(-hdg_rad) * Quat::from_rotation_z(-12.0_f32.to_radians());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fms_vnav_top_of_descent_guidance() {
        let mut route = FmsRoute::default();
        route.add_waypoint("SEA", 47.435, -122.309, 3000.0);

        let g_before = route.compute_vnav_guidance(15_000.0, 50.0, 280.0).unwrap();
        assert!(!g_before.descending && g_before.dist_to_tod_nm > 10.0);

        let g_desc = route.compute_vnav_guidance(15_000.0, 35.0, 280.0).unwrap();
        assert!(
            g_desc.descending && g_desc.required_vs_fpm < -1000.0,
            "Past T/D VNAV must command descent (desc={}, vs={:.0})",
            g_desc.descending,
            g_desc.required_vs_fpm
        );
    }

    #[test]
    fn aerial_refueling_tanker_contact_transfers_fuel() {
        let mut tanker = AerialTankerState::ahead_of(Vec3::new(0.0, 4000.0, 0.0), Quat::IDENTITY, 130.0);
        let mut fuel = 1200.0_f32;
        let probe_pos = tanker.drogue_pos() + Vec3::new(0.0, 0.0, -2.0);
        let connected = tanker.step(1.0, probe_pos + Vec3::new(0.0, 0.0, -130.0), &mut fuel, 5000.0);
        assert!(connected, "Probe inside 12m envelope must achieve drogue contact");
        assert!(fuel > 1240.0 && tanker.fuel_transferred_kg > 40.0);
    }
}
