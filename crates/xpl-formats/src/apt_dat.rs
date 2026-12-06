use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AptDatError {
    #[error("failed to read apt.dat: {0}")]
    Io(#[from] std::io::Error),
    #[error("airport '{0}' not found in apt.dat")]
    NotFound(String),
}

#[derive(Debug, Clone)]
pub struct Runway {
    pub width_m: f32,
    pub surface_code: i32,
    pub end1_name: String,
    pub end1_lat: f64,
    pub end1_lon: f64,
    pub end2_name: String,
    pub end2_lat: f64,
    pub end2_lon: f64,
}

#[derive(Debug, Clone)]
pub struct TaxiwayPoly {
    pub surface_code: i32,
    /// Outer boundary loop vertices as `(lat_deg, lon_deg)`.
    pub nodes: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct AirportGate {
    pub name: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub heading_deg: f32,
}

#[derive(Debug, Clone)]
pub struct PaintedLine {
    /// X-Plane apt.dat line type (1=solid yellow centerline, 2=broken yellow, 3=double solid yellow, 4=hold short, etc.)
    pub line_type: i32,
    pub nodes: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct AirportBeacon {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub color_code: i32,
}

#[derive(Debug, Clone)]
pub struct AirportWindsock {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub lit: bool,
}

#[derive(Debug, Clone)]
pub struct TaxiSign {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub heading_deg: f32,
    pub text: String,
}

/// ATC Taxi Network graph node (`apt.dat` v1000 row code `1201`).
#[derive(Debug, Clone)]
pub struct TaxiNode {
    pub id: i32,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub usage: String,
    pub name: String,
}

/// ATC Taxi Network directed/bidirectional edge (`apt.dat` v1000 row code `1202`).
#[derive(Debug, Clone)]
pub struct TaxiEdge {
    pub from_id: i32,
    pub to_id: i32,
    pub oneway: bool,
    pub is_runway: bool,
    pub name: String,
}

/// Computed A* shortest taxi route along the airport ATC taxi network.
#[derive(Debug, Clone, Default)]
pub struct TaxiRoute {
    pub node_ids: Vec<i32>,
    pub waypoints: Vec<(f64, f64)>,
    pub taxiway_names: Vec<String>,
    pub total_dist_m: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Airport {
    pub icao: String,
    pub name: String,
    pub elevation_ft: f32,
    pub runways: Vec<Runway>,
    pub taxiways: Vec<TaxiwayPoly>,
    pub gates: Vec<AirportGate>,
    pub linear_features: Vec<PaintedLine>,
    pub beacons: Vec<AirportBeacon>,
    pub windsocks: Vec<AirportWindsock>,
    pub taxi_signs: Vec<TaxiSign>,
    pub taxi_nodes: Vec<TaxiNode>,
    pub taxi_edges: Vec<TaxiEdge>,
}

impl Airport {
    pub fn elevation_m(&self) -> f32 {
        self.elevation_ft * 0.3048
    }

    /// Find the closest ATC taxi-network node ID to a given `(lat_deg, lon_deg)`.
    pub fn nearest_taxi_node(&self, lat_deg: f64, lon_deg: f64) -> Option<i32> {
        let cos_lat = lat_deg.to_radians().cos().max(0.1);
        self.taxi_nodes
            .iter()
            .min_by(|a, b| {
                let da = (a.lat_deg - lat_deg).powi(2) + ((a.lon_deg - lon_deg) * cos_lat).powi(2);
                let db = (b.lat_deg - lat_deg).powi(2) + ((b.lon_deg - lon_deg) * cos_lat).powi(2);
                da.total_cmp(&db)
            })
            .map(|n| n.id)
    }

    /// Compute shortest taxi route using A* over `apt.dat` `1201`/`1202` ATC taxi graph.
    pub fn find_taxi_route(&self, start_id: i32, goal_id: i32) -> Option<TaxiRoute> {
        use std::cmp::Ordering;
        use std::collections::{BinaryHeap, HashMap};

        let mut node_map: HashMap<i32, &TaxiNode> = HashMap::with_capacity(self.taxi_nodes.len());
        for n in &self.taxi_nodes {
            node_map.insert(n.id, n);
        }
        let goal_node = *node_map.get(&goal_id)?;
        if !node_map.contains_key(&start_id) {
            return None;
        }
        let approx_dist_m = |a: &TaxiNode, b: &TaxiNode| -> f32 {
            let dlat = (b.lat_deg - a.lat_deg) * 111_320.0;
            let dlon = (b.lon_deg - a.lon_deg) * 111_320.0 * a.lat_deg.to_radians().cos().max(0.1);
            (dlat * dlat + dlon * dlon).sqrt() as f32
        };

        // Build adjacency list
        let mut adj: HashMap<i32, Vec<(i32, f32, String)>> = HashMap::new();
        for e in &self.taxi_edges {
            if let (Some(&na), Some(&nb)) = (node_map.get(&e.from_id), node_map.get(&e.to_id)) {
                let w = approx_dist_m(na, nb) * if e.is_runway { 1.35 } else { 1.0 };
                adj.entry(e.from_id)
                    .or_default()
                    .push((e.to_id, w, e.name.clone()));
                if !e.oneway {
                    adj.entry(e.to_id)
                        .or_default()
                        .push((e.from_id, w, e.name.clone()));
                }
            }
        }

        #[derive(Clone, Copy)]
        struct State {
            f: f32,
            g: f32,
            id: i32,
        }
        impl PartialEq for State {
            fn eq(&self, other: &Self) -> bool {
                self.id == other.id
            }
        }
        impl Eq for State {}
        impl Ord for State {
            fn cmp(&self, other: &Self) -> Ordering {
                other.f.total_cmp(&self.f)
            }
        }
        impl PartialOrd for State {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let mut heap = BinaryHeap::new();
        let mut g_score: HashMap<i32, f32> = HashMap::new();
        let mut came_from: HashMap<i32, (i32, String)> = HashMap::new();

        g_score.insert(start_id, 0.0);
        heap.push(State {
            f: approx_dist_m(node_map[&start_id], goal_node),
            g: 0.0,
            id: start_id,
        });

        while let Some(cur) = heap.pop() {
            if cur.id == goal_id {
                let mut ids = vec![goal_id];
                let mut names_rev = Vec::new();
                let mut walk = goal_id;
                while let Some((prev, ename)) = came_from.get(&walk) {
                    ids.push(*prev);
                    if !ename.is_empty() {
                        names_rev.push(ename.clone());
                    }
                    walk = *prev;
                }
                ids.reverse();
                names_rev.reverse();
                let mut taxiway_names: Vec<String> = Vec::new();
                for nm in names_rev {
                    if taxiway_names.last() != Some(&nm) {
                        taxiway_names.push(nm);
                    }
                }
                let waypoints = ids
                    .iter()
                    .filter_map(|id| node_map.get(id).map(|n| (n.lat_deg, n.lon_deg)))
                    .collect();
                return Some(TaxiRoute {
                    node_ids: ids,
                    waypoints,
                    taxiway_names,
                    total_dist_m: cur.g,
                });
            }
            if cur.g > *g_score.get(&cur.id).unwrap_or(&f32::INFINITY) + 0.1 {
                continue;
            }
            if let Some(neighbors) = adj.get(&cur.id) {
                for (next_id, cost, ename) in neighbors {
                    let tentative_g = cur.g + *cost;
                    if tentative_g < *g_score.get(next_id).unwrap_or(&f32::INFINITY) {
                        g_score.insert(*next_id, tentative_g);
                        came_from.insert(*next_id, (cur.id, ename.clone()));
                        let h = approx_dist_m(node_map[next_id], goal_node);
                        heap.push(State {
                            f: tentative_g + h,
                            g: tentative_g,
                            id: *next_id,
                        });
                    }
                }
            }
        }
        None
    }
}

fn parse_airport_header(line: &str) -> Option<(String, String, f32)> {
    // Format: 1 <elev_ft> <tower> <default_bldgs> <ICAO> <Name...>
    let mut parts = line.split_whitespace();
    let code = parts.next()?;
    if code != "1" {
        return None;
    }
    let elev_ft = parts.next()?.parse::<f32>().ok()?;
    let _tower = parts.next()?;
    let _bldgs = parts.next()?;
    let icao = parts.next()?.to_string();
    let name = parts.collect::<Vec<_>>().join(" ");
    Some((icao, name, elev_ft))
}

fn parse_runway_100(line: &str) -> Option<Runway> {
    // Format: 100 <width_m> <surface> <shoulder> <smoothness> <center_lights> <edge_lights> <auto_dist>
    //         <end1_name> <end1_lat> <end1_lon> <disp> <overrun> <markings> <approach> <tdz> <reil>
    //         <end2_name> <end2_lat> <end2_lon> ...
    let toks: Vec<&str> = line.split_whitespace().collect();
    if toks.len() < 20 || toks[0] != "100" {
        return None;
    }
    let width_m = toks[1].parse::<f32>().ok()?;
    let surface_code = toks[2].parse::<i32>().unwrap_or(1);
    let end1_name = toks[8].to_string();
    let end1_lat = toks[9].parse::<f64>().ok()?;
    let end1_lon = toks[10].parse::<f64>().ok()?;
    let end2_name = toks[17].to_string();
    let end2_lat = toks[18].parse::<f64>().ok()?;
    let end2_lon = toks[19].parse::<f64>().ok()?;

    Some(Runway {
        width_m,
        surface_code,
        end1_name,
        end1_lat,
        end1_lon,
        end2_name,
        end2_lat,
        end2_lon,
    })
}

/// Stream-parse `apt.dat` and return the first airport matching `icao` (case-insensitive).
pub fn find_airport(apt_dat_path: &Path, icao: &str) -> Result<Airport, AptDatError> {
    let file = File::open(apt_dat_path)?;
    let reader = BufReader::with_capacity(256 * 1024, file);
    let target = icao.trim().to_ascii_uppercase();

    let mut current: Option<Airport> = None;
    let mut cur_taxiway: Option<TaxiwayPoly> = None;
    let mut cur_line: Option<PaintedLine> = None;
    let mut in_outer_loop = false;
    let mut in_linear_feature = false;

    for line_res in reader.lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("1 ") || trimmed.starts_with("1\t") {
            if let Some(mut ap) = current.take() {
                if let Some(tw) = cur_taxiway.take() {
                    if tw.nodes.len() >= 3 {
                        ap.taxiways.push(tw);
                    }
                }
                if let Some(pl) = cur_line.take() {
                    if pl.nodes.len() >= 2 {
                        ap.linear_features.push(pl);
                    }
                }
                return Ok(ap);
            }
            if let Some((code, name, elev_ft)) = parse_airport_header(trimmed) {
                if code.to_ascii_uppercase() == target {
                    current = Some(Airport {
                        icao: code,
                        name,
                        elevation_ft: elev_ft,
                        ..Default::default()
                    });
                }
            }
        } else if let Some(ap) = current.as_mut() {
            if trimmed.starts_with("18 ") {
                // 18 <lat> <lon> <color_code> <name...>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 4 {
                    if let (Ok(lat), Ok(lon)) = (parts[1].parse::<f64>(), parts[2].parse::<f64>()) {
                        ap.beacons.push(AirportBeacon {
                            lat_deg: lat,
                            lon_deg: lon,
                            color_code: parts[3].parse::<i32>().unwrap_or(1),
                        });
                    }
                }
            } else if trimmed.starts_with("19 ") {
                // 19 <lat> <lon> <lit> <name...>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 4 {
                    if let (Ok(lat), Ok(lon)) = (parts[1].parse::<f64>(), parts[2].parse::<f64>()) {
                        ap.windsocks.push(AirportWindsock {
                            lat_deg: lat,
                            lon_deg: lon,
                            lit: parts[3].parse::<i32>().unwrap_or(0) != 0,
                        });
                    }
                }
            } else if trimmed.starts_with("20 ") {
                // 20 <lat> <lon> <hdg> <0> <size> <text>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 7 {
                    if let (Ok(lat), Ok(lon), Ok(hdg)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[3].parse::<f32>(),
                    ) {
                        ap.taxi_signs.push(TaxiSign {
                            lat_deg: lat,
                            lon_deg: lon,
                            heading_deg: hdg,
                            text: parts[6..].join(" "),
                        });
                    }
                }
            } else if trimmed.starts_with("120 ") {
                if let Some(pl) = cur_line.take() {
                    if pl.nodes.len() >= 2 {
                        ap.linear_features.push(pl);
                    }
                }
                in_outer_loop = false;
                in_linear_feature = true;
                cur_line = Some(PaintedLine {
                    line_type: 1,
                    nodes: Vec::new(),
                });
            } else if trimmed.starts_with("1300 ") {
                // 1300 <lat> <lon> <hdg> <type> <equip> <name...>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 7 {
                    if let (Ok(lat), Ok(lon), Ok(hdg)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[3].parse::<f32>(),
                    ) {
                        ap.gates.push(AirportGate {
                            name: parts[6..].join(" "),
                            lat_deg: lat,
                            lon_deg: lon,
                            heading_deg: hdg,
                        });
                    }
                }
            } else if trimmed.starts_with("15 ") {
                // Legacy 15 <lat> <lon> <hdg> <name...>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 5 {
                    if let (Ok(lat), Ok(lon), Ok(hdg)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[3].parse::<f32>(),
                    ) {
                        ap.gates.push(AirportGate {
                            name: parts[4..].join(" "),
                            lat_deg: lat,
                            lon_deg: lon,
                            heading_deg: hdg,
                        });
                    }
                }
            } else if trimmed.starts_with("100 ") {
                if let Some(tw) = cur_taxiway.take() {
                    if tw.nodes.len() >= 3 {
                        ap.taxiways.push(tw);
                    }
                }
                in_outer_loop = false;
                if let Some(rwy) = parse_runway_100(trimmed) {
                    ap.runways.push(rwy);
                }
            } else if trimmed.starts_with("1201 ") {
                // ATC Taxi Network Node: 1201 <lat> <lon> <usage> <id> [name...]
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 5 {
                    if let (Ok(lat), Ok(lon), Ok(id)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[4].parse::<i32>(),
                    ) {
                        let usage = parts[3].to_string();
                        let name = if parts.len() > 5 {
                            parts[5..].join(" ")
                        } else {
                            String::new()
                        };
                        ap.taxi_nodes.push(TaxiNode {
                            id,
                            lat_deg: lat,
                            lon_deg: lon,
                            usage,
                            name,
                        });
                    }
                }
            } else if trimmed.starts_with("1202 ") {
                // ATC Taxi Network Edge: 1202 <from_id> <to_id> <oneway|twoway> <runway|taxiway_X> [name...]
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 5 {
                    if let (Ok(from_id), Ok(to_id)) =
                        (parts[1].parse::<i32>(), parts[2].parse::<i32>())
                    {
                        let oneway = parts[3].eq_ignore_ascii_case("oneway");
                        let is_runway = parts[4].eq_ignore_ascii_case("runway");
                        let name = if parts.len() > 5 {
                            parts[5..].join(" ")
                        } else {
                            String::new()
                        };
                        ap.taxi_edges.push(TaxiEdge {
                            from_id,
                            to_id,
                            oneway,
                            is_runway,
                            name,
                        });
                    }
                }
            } else if trimmed.starts_with("110 ") {
                if let Some(tw) = cur_taxiway.take() {
                    if tw.nodes.len() >= 3 {
                        ap.taxiways.push(tw);
                    }
                }
                if let Some(pl) = cur_line.take() {
                    if pl.nodes.len() >= 2 {
                        ap.linear_features.push(pl);
                    }
                }
                in_linear_feature = false;
                let surf = trimmed
                    .split_whitespace()
                    .nth(1)
                    .and_then(|s| s.parse::<i32>().ok())
                    .unwrap_or(1);
                cur_taxiway = Some(TaxiwayPoly {
                    surface_code: surf,
                    nodes: Vec::new(),
                });
                in_outer_loop = true;
            } else if in_linear_feature
                && (trimmed.starts_with("111 ")
                    || trimmed.starts_with("112 ")
                    || trimmed.starts_with("115 ")
                    || trimmed.starts_with("116 "))
            {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                let code = parts.first().copied().unwrap_or("");
                if parts.len() >= 3 {
                    if let (Ok(lat), Ok(lon)) = (parts[1].parse::<f64>(), parts[2].parse::<f64>()) {
                        if let Some(pl) = cur_line.as_mut() {
                            if pl.nodes.is_empty() {
                                let style_idx = if code == "112" || code == "116" { 5 } else { 3 };
                                if let Some(st) = parts.get(style_idx).and_then(|s| s.parse::<i32>().ok()) {
                                    if st > 0 {
                                        pl.line_type = st;
                                    }
                                }
                            }
                            pl.nodes.push((lat, lon));
                        }
                    }
                }
                if code == "115" || code == "116" {
                    if let Some(pl) = cur_line.take() {
                        if pl.nodes.len() >= 2 {
                            ap.linear_features.push(pl);
                        }
                    }
                    in_linear_feature = false;
                }
            } else if in_outer_loop
                && (trimmed.starts_with("111 ")
                    || trimmed.starts_with("112 ")
                    || trimmed.starts_with("113 ")
                    || trimmed.starts_with("114 "))
            {
                let mut parts = trimmed.split_whitespace();
                let code = parts.next().unwrap_or("");
                if let (Some(lat_s), Some(lon_s)) = (parts.next(), parts.next()) {
                    if let (Ok(lat), Ok(lon)) = (lat_s.parse::<f64>(), lon_s.parse::<f64>()) {
                        if let Some(tw) = cur_taxiway.as_mut() {
                            tw.nodes.push((lat, lon));
                        }
                    }
                }
                if code == "113" || code == "114" {
                    // End of outer loop (ignore inner holes for Milestone 3)
                    if let Some(tw) = cur_taxiway.take() {
                        if tw.nodes.len() >= 3 {
                            ap.taxiways.push(tw);
                        }
                    }
                    in_outer_loop = false;
                }
            }
        }
    }

    if let Some(mut ap) = current {
        if let Some(tw) = cur_taxiway.take() {
            if tw.nodes.len() >= 3 {
                ap.taxiways.push(tw);
            }
        }
        return Ok(ap);
    }

    Err(AptDatError::NotFound(target))
}

/// Return up to `limit` airports whose ICAO or name contains `query` (case-insensitive)
/// and that have at least one land runway.
pub fn search_airports(
    apt_dat_path: &Path,
    query: &str,
    limit: usize,
) -> Result<Vec<Airport>, AptDatError> {
    let file = File::open(apt_dat_path)?;
    let reader = BufReader::with_capacity(256 * 1024, file);
    let q = query.trim().to_ascii_uppercase();

    let mut results = Vec::new();
    let mut current: Option<Airport> = None;

    for line_res in reader.lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("1 ") || trimmed.starts_with("1\t") {
            if let Some(ap) = current.take() {
                if !ap.runways.is_empty() {
                    results.push(ap);
                    if results.len() >= limit {
                        return Ok(results);
                    }
                }
            }
            if let Some((code, name, elev_ft)) = parse_airport_header(trimmed) {
                if q.is_empty()
                    || code.to_ascii_uppercase().contains(&q)
                    || name.to_ascii_uppercase().contains(&q)
                {
                    current = Some(Airport {
                        icao: code,
                        name,
                        elevation_ft: elev_ft,
                        ..Default::default()
                    });
                }
            }
        } else if let Some(ap) = current.as_mut() {
            if trimmed.starts_with("1300 ") {
                // 1300 <lat> <lon> <hdg> <type> <equip> <name...>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 7 {
                    if let (Ok(lat), Ok(lon), Ok(hdg)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[3].parse::<f32>(),
                    ) {
                        ap.gates.push(AirportGate {
                            name: parts[6..].join(" "),
                            lat_deg: lat,
                            lon_deg: lon,
                            heading_deg: hdg,
                        });
                    }
                }
            } else if trimmed.starts_with("15 ") {
                // Legacy 15 <lat> <lon> <hdg> <name...>
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 5 {
                    if let (Ok(lat), Ok(lon), Ok(hdg)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[3].parse::<f32>(),
                    ) {
                        ap.gates.push(AirportGate {
                            name: parts[4..].join(" "),
                            lat_deg: lat,
                            lon_deg: lon,
                            heading_deg: hdg,
                        });
                    }
                }
            } else if trimmed.starts_with("100 ") {
                if let Some(rwy) = parse_runway_100(trimmed) {
                    ap.runways.push(rwy);
                }
            }
        }
    }

    if let Some(ap) = current {
        if !ap.runways.is_empty() && results.len() < limit {
            results.push(ap);
        }
    }

    Ok(results)
}
