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
