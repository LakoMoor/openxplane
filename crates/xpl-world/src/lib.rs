use glam::Vec3;
use std::collections::{HashMap, HashSet};
use xpl_formats::{Airport, DsfTile, Runway};

const EARTH_RADIUS_M: f64 = 6_378_137.0;

/// International Standard Atmosphere (ISA) state at a given geometric altitude.
#[derive(Debug, Clone, Copy)]
pub struct IsaAtmosphere {
    pub altitude_m: f32,
    pub temperature_k: f32,
    pub pressure_pa: f32,
    pub density_kg_m3: f32,
    pub speed_of_sound_mps: f32,
}

impl IsaAtmosphere {
    pub fn at_altitude_m(altitude_m: f32) -> Self {
        let h = altitude_m.clamp(-500.0, 120_000.0);
        let t0 = 288.15_f32;
        let p0 = 101_325.0_f32;
        let g = 9.80665_f32;
        let r = 287.058_f32;

        let (temp, press) = if h <= 11_000.0 {
            let lapse = 0.0065_f32;
            let t = t0 - lapse * h;
            let p = p0 * (t / t0).powf(g / (r * lapse));
            (t, p)
        } else if h <= 47_000.0 {
            let t11 = 216.65_f32;
            let p11 = 22_632.06_f32;
            let p = p11 * (-(g * (h - 11_000.0)) / (r * t11)).exp();
            (t11, p)
        } else {
            // Mesosphere & lower thermosphere up to 120 km Karman line
            let t47 = 200.0_f32;
            let p47 = 110.9_f32;
            let p = p47 * (-(h - 47_000.0) / 7200.0).exp();
            (t47, p)
        };

        let density = press / (r * temp);
        let speed_of_sound = (1.4 * r * temp).sqrt();

        Self {
            altitude_m: h,
            temperature_k: temp,
            pressure_pa: press,
            density_kg_m3: density,
            speed_of_sound_mps: speed_of_sound,
        }
    }
}

/// Tangent-plane local coordinate projection matching X-Plane OpenGL world space:
/// +X = East, +Y = Up, -Z = North.
#[derive(Debug, Clone, Copy)]
pub struct LocalProjection {
    pub origin_lat_deg: f64,
    pub origin_lon_deg: f64,
    pub origin_elev_m: f32,
}

impl LocalProjection {
    pub fn new(origin_lat_deg: f64, origin_lon_deg: f64, origin_elev_m: f32) -> Self {
        Self {
            origin_lat_deg,
            origin_lon_deg,
            origin_elev_m,
        }
    }

    pub fn latlon_to_local(&self, lat_deg: f64, lon_deg: f64, elev_m: f32) -> Vec3 {
        let dlat = (lat_deg - self.origin_lat_deg).to_radians();
        let dlon = (lon_deg - self.origin_lon_deg).to_radians();
        let cos_lat = self.origin_lat_deg.to_radians().cos();

        let east = (dlon * cos_lat * EARTH_RADIUS_M) as f32;
        let north = (dlat * EARTH_RADIUS_M) as f32;
        let up = elev_m - self.origin_elev_m;
        Vec3::new(east, up, -north)
    }

    pub fn local_to_latlon(&self, x_east: f32, z_south: f32) -> (f64, f64) {
        let cos_lat = self.origin_lat_deg.to_radians().cos().max(1e-4);
        let north = -(z_south as f64);
        let east = x_east as f64;
        let lat = self.origin_lat_deg + (north / EARTH_RADIUS_M).to_degrees();
        let lon = self.origin_lon_deg + (east / (EARTH_RADIUS_M * cos_lat)).to_degrees();
        (lat, lon)
    }
}

/// Local-space runway, taxiway, and multi-tile DSF terrain elevation field around an airport.
#[derive(Debug, Clone)]
pub struct RunwayScene {
    pub airport_icao: String,
    pub airport_name: String,
    pub elevation_m: f32,
    pub projection: LocalProjection,
    pub runways: Vec<LocalRunway>,
    pub taxiways: Vec<LocalTaxiway>,
    pub gates: Vec<LocalGate>,
    pub painted_lines: Vec<LocalPaintedLine>,
    pub beacons: Vec<LocalBeacon>,
    pub windsocks: Vec<LocalWindsock>,
    pub taxi_signs: Vec<LocalTaxiSign>,
    /// Underlying `apt.dat` airport graph (`1201`/`1202` ATC taxi network) for A* routing.
    pub airport_graph: Airport,
    /// Loaded 1°×1° DSF terrain tiles keyed by `(lat.floor() as i32, lon.floor() as i32)`.
    pub dsf_tiles: HashMap<(i32, i32), DsfTile>,
    /// Coordinates already probed on disk so missing ocean/uninstalled tiles are not re-read.
    pub attempted_tiles: HashSet<(i32, i32)>,
}

#[derive(Debug, Clone)]
pub struct LocalRunway {
    pub end1_name: String,
    pub end2_name: String,
    pub end1: Vec3,
    pub end2: Vec3,
    pub center: Vec3,
    pub length_m: f32,
    pub width_m: f32,
    /// Heading in radians clockwise from North (-Z)
    pub heading_rad: f32,
}

#[derive(Debug, Clone)]
pub struct LocalTaxiway {
    pub surface_code: i32,
    pub points: Vec<Vec3>,
}

#[derive(Debug, Clone)]
pub struct LocalGate {
    pub name: String,
    pub position: Vec3,
    pub heading_rad: f32,
}

#[derive(Debug, Clone)]
pub struct LocalPaintedLine {
    pub line_type: i32,
    pub points: Vec<Vec3>,
}

#[derive(Debug, Clone)]
pub struct LocalBeacon {
    pub position: Vec3,
    pub color_code: i32,
}

#[derive(Debug, Clone)]
pub struct LocalWindsock {
    pub position: Vec3,
    pub lit: bool,
}

#[derive(Debug, Clone)]
pub struct LocalTaxiSign {
    pub position: Vec3,
    pub heading_rad: f32,
    pub text: String,
}

impl RunwayScene {
    pub fn from_airport(airport: &Airport) -> Self {
        Self::from_airport_with_dsf(airport, None)
    }

    pub fn from_airport_with_dsf(airport: &Airport, dsf_terrain: Option<DsfTile>) -> Self {
        let elev_m = airport.elevation_m();
        let (orig_lat, orig_lon) = airport
            .runways
            .first()
            .map(|r| (r.end1_lat, r.end1_lon))
            .unwrap_or((47.449, -122.309));

        let proj = LocalProjection::new(orig_lat, orig_lon, elev_m);
        let runways = airport
            .runways
            .iter()
            .map(|r| local_runway_from(&proj, r, elev_m))
            .collect();
        let taxiways = airport
            .taxiways
            .iter()
            .filter(|t| t.nodes.len() >= 3)
            .map(|t| LocalTaxiway {
                surface_code: t.surface_code,
                points: t
                    .nodes
                    .iter()
                    .map(|&(lat, lon)| proj.latlon_to_local(lat, lon, elev_m))
                    .collect(),
            })
            .collect();

        let gates = airport
            .gates
            .iter()
            .map(|g| LocalGate {
                name: g.name.clone(),
                position: proj.latlon_to_local(g.lat_deg, g.lon_deg, elev_m),
                heading_rad: g.heading_deg.to_radians(),
            })
            .collect();

        let painted_lines = airport
            .linear_features
            .iter()
            .filter(|l| l.nodes.len() >= 2)
            .map(|l| LocalPaintedLine {
                line_type: l.line_type,
                points: l
                    .nodes
                    .iter()
                    .map(|&(lat, lon)| proj.latlon_to_local(lat, lon, elev_m))
                    .collect(),
            })
            .collect();

        let beacons = airport
            .beacons
            .iter()
            .map(|b| LocalBeacon {
                position: proj.latlon_to_local(b.lat_deg, b.lon_deg, elev_m),
                color_code: b.color_code,
            })
            .collect();

        let windsocks = airport
            .windsocks
            .iter()
            .map(|w| LocalWindsock {
                position: proj.latlon_to_local(w.lat_deg, w.lon_deg, elev_m),
                lit: w.lit,
            })
            .collect();

        let taxi_signs = airport
            .taxi_signs
            .iter()
            .map(|s| LocalTaxiSign {
                position: proj.latlon_to_local(s.lat_deg, s.lon_deg, elev_m),
                heading_rad: s.heading_deg.to_radians(),
                text: s.text.clone(),
            })
            .collect();

        let mut dsf_tiles = HashMap::new();
        let mut attempted_tiles = HashSet::new();
        if let Some(tile) = dsf_terrain {
            let key = (tile.south_deg.floor() as i32, tile.west_deg.floor() as i32);
            attempted_tiles.insert(key);
            dsf_tiles.insert(key, tile);
        }

        Self {
            airport_icao: airport.icao.clone(),
            airport_name: airport.name.clone(),
            elevation_m: elev_m,
            projection: proj,
            runways,
            taxiways,
            gates,
            painted_lines,
            beacons,
            windsocks,
            taxi_signs,
            airport_graph: airport.clone(),
            dsf_tiles,
            attempted_tiles,
        }
    }

    /// Compute an A* shortest taxi route in local airport meters between two world positions.
    pub fn compute_taxi_route_local(
        &self,
        from_pos: Vec3,
        to_pos: Vec3,
    ) -> Option<(xpl_formats::TaxiRoute, Vec<Vec3>)> {
        let (lat0, lon0) = self.projection.local_to_latlon(from_pos.x, from_pos.z);
        let (lat1, lon1) = self.projection.local_to_latlon(to_pos.x, to_pos.z);
        let n0 = self.airport_graph.nearest_taxi_node(lat0, lon0)?;
        let n1 = self.airport_graph.nearest_taxi_node(lat1, lon1)?;
        let route = self.airport_graph.find_taxi_route(n0, n1)?;
        let pts = route
            .waypoints
            .iter()
            .map(|&(lat, lon)| self.projection.latlon_to_local(lat, lon, self.elevation_m))
            .collect();
        Some((route, pts))
    }

    /// Returns true if at least one 1°×1° DSF terrain tile is loaded.
    pub fn has_any_dsf(&self) -> bool {
        !self.dsf_tiles.is_empty()
    }

    /// Number of currently loaded 1°×1° DSF terrain tiles.
    pub fn loaded_dsf_count(&self) -> usize {
        self.dsf_tiles.len()
    }

    /// Register the result of probing a 1°×1° DSF tile `(lat_i, lon_i)`.
    /// Returns `true` if a new tile was actually inserted.
    pub fn insert_dsf_tile(&mut self, lat_i: i32, lon_i: i32, tile: Option<DsfTile>) -> bool {
        self.attempted_tiles.insert((lat_i, lon_i));
        if let Some(t) = tile {
            self.dsf_tiles.insert((lat_i, lon_i), t).is_none()
        } else {
            false
        }
    }

    /// Compute 1°×1° tile keys `(lat.floor() as i32, lon.floor() as i32)` around `(lat_deg, lon_deg)`
    /// that have not yet been probed on disk. Includes neighboring tiles whenever the position is
    /// within `margin_deg` (e.g. `0.35°`) of a tile boundary.
    pub fn missing_tile_coords_around(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        margin_deg: f64,
    ) -> Vec<(i32, i32)> {
        let base_lat = lat_deg.floor() as i32;
        let base_lon = lon_deg.floor() as i32;
        let frac_lat = lat_deg - base_lat as f64;
        let frac_lon = lon_deg - base_lon as f64;

        let mut lats = vec![base_lat];
        if frac_lat < margin_deg {
            lats.push(base_lat - 1);
        }
        if frac_lat > 1.0 - margin_deg {
            lats.push(base_lat + 1);
        }

        let mut lons = vec![base_lon];
        if frac_lon < margin_deg {
            lons.push(base_lon - 1);
        }
        if frac_lon > 1.0 - margin_deg {
            lons.push(base_lon + 1);
        }

        let mut missing = Vec::new();
        for &la in &lats {
            for &lo in &lons {
                if !self.attempted_tiles.contains(&(la, lo)) {
                    missing.push((la, lo));
                }
            }
        }
        missing
    }

    /// Returns a clean spawn position (near end1 of the primary runway, 35m past threshold)
    /// and initial yaw heading (radians, 0 = North/-Z, clockwise positive).
    pub fn primary_spawn(&self) -> (Vec3, f32) {
        if let Some(rwy) = self.runways.first() {
            let dir = (rwy.end2 - rwy.end1).normalize_or_zero();
            let pos = rwy.end1 + dir * 35.0;
            (Vec3::new(pos.x, 0.0, pos.z), rwy.heading_rad)
        } else {
            (Vec3::ZERO, 0.0)
        }
    }

    /// Sample local ground height (Y in meters relative to airport elevation).
    /// Queries the multi-tile DSF cache by `(lat.floor(), lon.floor())` and smoothly
    /// flattens within ~450m–1200m of airport runways so runways & taxiways remain level.
    pub fn sample_ground_y_local(&self, x: f32, z: f32) -> f32 {
        if self.dsf_tiles.is_empty() {
            return 0.0;
        }
        let (lat, lon) = self.projection.local_to_latlon(x, z);
        let key = (lat.floor() as i32, lon.floor() as i32);
        let Some(tile) = self.dsf_tiles.get(&key) else {
            return 0.0;
        };
        let Some(elev_msl) = tile.sample_elevation_m(lat, lon) else {
            return 0.0;
        };
        let raw_local = elev_msl - self.elevation_m;

        // Distance to nearest runway centerline segment
        let mut min_dist = f32::MAX;
        for rwy in &self.runways {
            let d = dist_point_to_segment_xz(x, z, rwy.end1, rwy.end2);
            if d < min_dist {
                min_dist = d;
            }
        }

        // Flat airport apron zone (0..450m), smooth cubic blend (450m..1200m), full DSF terrain beyond
        if min_dist <= 450.0 {
            0.0
        } else if min_dist < 1200.0 {
            let t = (min_dist - 450.0) / 750.0;
            let smooth = t * t * (3.0 - 2.0 * t);
            raw_local * smooth
        } else {
            raw_local
        }
    }

    /// True elevation MSL (meters) at local `(x, z)` including runway flattening.
    pub fn sample_elevation_msl(&self, x: f32, z: f32) -> f32 {
        self.elevation_m + self.sample_ground_y_local(x, z)
    }
}

fn dist_point_to_segment_xz(px: f32, pz: f32, a: Vec3, b: Vec3) -> f32 {
    let abx = b.x - a.x;
    let abz = b.z - a.z;
    let apx = px - a.x;
    let apz = pz - a.z;
    let ab_len_sq = (abx * abx + abz * abz).max(1e-4);
    let t = ((apx * abx + apz * abz) / ab_len_sq).clamp(0.0, 1.0);
    let cx = a.x + abx * t;
    let cz = a.z + abz * t;
    ((px - cx).powi(2) + (pz - cz).powi(2)).sqrt()
}

fn local_runway_from(proj: &LocalProjection, r: &Runway, elev_m: f32) -> LocalRunway {
    let end1 = proj.latlon_to_local(r.end1_lat, r.end1_lon, elev_m);
    let end2 = proj.latlon_to_local(r.end2_lat, r.end2_lon, elev_m);
    let delta = end2 - end1;
    let length_m = Vec3::new(delta.x, 0.0, delta.z).length().max(100.0);
    let heading_rad = delta.x.atan2(-delta.z);
    LocalRunway {
        end1_name: r.end1_name.clone(),
        end2_name: r.end2_name.clone(),
        end1,
        end2,
        center: (end1 + end2) * 0.5,
        length_m,
        width_m: r.width_m.max(12.0),
        heading_rad,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use xpl_formats::{find_terrain_dsf, DemRaster};

    fn make_flat_tile(lat_i: i32, lon_i: i32, elev_m: f32) -> DsfTile {
        DsfTile {
            west_deg: lon_i as f64,
            east_deg: (lon_i + 1) as f64,
            south_deg: lat_i as f64,
            north_deg: (lat_i + 1) as f64,
            properties: HashMap::new(),
            dem: Some(DemRaster {
                width: 2,
                height: 2,
                scale: 1.0,
                offset: 0.0,
                post_centric: true,
                elevations_m: vec![elev_m; 4],
            }),
            object_defs: Vec::new(),
            placements: Vec::new(),
            polygon_defs: Vec::new(),
            polygon_placements: Vec::new(),
            road_chains: Vec::new(),
        }
    }

    #[test]
    fn multi_tile_dsf_streaming_and_sampling() {
        let airport = Airport {
            icao: "KSEA".to_string(),
            name: "Seattle-Tacoma".to_string(),
            elevation_ft: 432.0,
            runways: vec![Runway {
                width_m: 45.0,
                surface_code: 1,
                end1_name: "16L".to_string(),
                end1_lat: 47.463,
                end1_lon: -122.307,
                end2_name: "34R".to_string(),
                end2_lat: 47.431,
                end2_lon: -122.307,
            }],
            taxiways: Vec::new(),
            gates: Vec::new(),
            ..Default::default()
        };

        let mut scene = RunwayScene::from_airport(&airport);
        // Near eastern boundary of -123 tile (-122.10 is 0.10 deg from -122.00)
        let missing = scene.missing_tile_coords_around(47.45, -122.10, 0.35);
        assert!(missing.contains(&(47, -123)));
        assert!(missing.contains(&(47, -122)));

        assert!(scene.insert_dsf_tile(47, -123, Some(make_flat_tile(47, -123, 150.0))));
        assert!(scene.insert_dsf_tile(47, -122, Some(make_flat_tile(47, -122, 620.0))));
        assert_eq!(scene.loaded_dsf_count(), 2);
        assert!(scene.missing_tile_coords_around(47.45, -122.10, 0.35).is_empty());

        // Point well inside -123 tile (> 1200m from runway) -> ~150m MSL
        let p_west = scene.projection.latlon_to_local(47.50, -122.50, scene.elevation_m);
        assert!((scene.sample_elevation_msl(p_west.x, p_west.z) - 150.0).abs() < 1.0);

        // Point across 1° boundary inside -122 tile -> ~620m MSL
        let p_east = scene.projection.latlon_to_local(47.50, -121.80, scene.elevation_m);
        assert!((scene.sample_elevation_msl(p_east.x, p_east.z) - 620.0).abs() < 1.0);
    }

    #[test]
    fn real_ksea_adjacent_dsf_tiles_load() {
        let xp_dir = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        if !xp_dir.is_dir() {
            return;
        }
        let t_west = find_terrain_dsf(xp_dir, 47.45, -122.31);
        let t_east = find_terrain_dsf(xp_dir, 47.45, -121.50);
        assert!(t_west.is_some(), "Expected +47-123.dsf in KSEA Demo Terrain");
        assert!(t_east.is_some(), "Expected +47-122.dsf in KSEA Demo Terrain");
        let (_, east_tile) = t_east.unwrap();
        // Cascade mountains in +47-122 should have significant elevation (> 500m)
        let casc_elev = east_tile.sample_elevation_m(47.45, -121.50).unwrap_or(0.0);
        assert!(casc_elev > 400.0, "Expected Cascade elevation > 400m, got {casc_elev}");
    }
}
