use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AwyDatError {
    #[error("failed to read earth_awy.dat: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone)]
pub struct AirwaySegment {
    pub fix_a: String,
    pub lat_a: f64,
    pub lon_a: f64,
    pub fix_b: String,
    pub lat_b: f64,
    pub lon_b: f64,
    pub high_alt: bool,
    pub base_fl: u32,
    pub top_fl: u32,
    pub airway_name: String,
}

/// Stream `Resources/default data/earth_awy.dat` (X-Plane 640 format) and return airway
/// segments connected to `fix_ident` (case-insensitive), up to `limit`.
pub fn find_airways_for_fix(
    path: &Path,
    fix_ident: &str,
    limit: usize,
) -> Result<Vec<AirwaySegment>, AwyDatError> {
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut buf = Vec::with_capacity(160);
    let mut out = Vec::new();
    let needle = fix_ident.trim().to_ascii_uppercase();
    if needle.is_empty() {
        return Ok(out);
    }

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 10 {
            continue;
        }
        if !parts[0].eq_ignore_ascii_case(&needle) && !parts[3].eq_ignore_ascii_case(&needle) {
            continue;
        }
        let (Ok(lat_a), Ok(lon_a), Ok(lat_b), Ok(lon_b)) = (
            parts[1].parse::<f64>(),
            parts[2].parse::<f64>(),
            parts[4].parse::<f64>(),
            parts[5].parse::<f64>(),
        ) else {
            continue;
        };
        let high_alt = parts[6] == "2";
        let base_fl = parts[7].parse::<u32>().unwrap_or(0);
        let top_fl = parts[8].parse::<u32>().unwrap_or(600);
        out.push(AirwaySegment {
            fix_a: parts[0].to_string(),
            lat_a,
            lon_a,
            fix_b: parts[3].to_string(),
            lat_b,
            lon_b,
            high_alt,
            base_fl,
            top_fl,
            airway_name: parts[9].to_string(),
        });
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct AirwayRouteFix {
    pub ident: String,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub via_airway: String,
}

fn haversine_nm(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let r_nm = 3440.065_f64;
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat * 0.5).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon * 0.5).sin().powi(2);
    2.0 * r_nm * a.sqrt().asin()
}

/// Auto-route between `(start_lat, start_lon)` and `(end_lat, end_lon)` using A* search
/// over real X-Plane `Resources/default data/earth_awy.dat` airway segments inside a
/// bounding corridor around the origin and destination.
pub fn find_airway_route(
    awy_path: &Path,
    start_lat: f64,
    start_lon: f64,
    end_lat: f64,
    end_lon: f64,
    max_hops: usize,
) -> Result<Vec<AirwayRouteFix>, AwyDatError> {
    use std::cmp::Ordering;
    use std::collections::{BinaryHeap, HashMap};

    let min_lat = start_lat.min(end_lat) - 2.5;
    let max_lat = start_lat.max(end_lat) + 2.5;
    let min_lon = start_lon.min(end_lon) - 3.5;
    let max_lon = start_lon.max(end_lon) + 3.5;

    let file = File::open(awy_path)?;
    let mut reader = BufReader::new(file);
    let mut buf = Vec::with_capacity(160);

    let mut nodes: Vec<(String, f64, f64)> = Vec::new();
    let mut node_ids: HashMap<String, usize> = HashMap::new();
    let mut adj: Vec<Vec<(usize, f64, String)>> = Vec::new();

    let get_or_insert = |ident: &str,
                         lat: f64,
                         lon: f64,
                         nodes: &mut Vec<(String, f64, f64)>,
                         node_ids: &mut HashMap<String, usize>,
                         adj: &mut Vec<Vec<(usize, f64, String)>>|
     -> usize {
        if let Some(&id) = node_ids.get(ident) {
            return id;
        }
        let id = nodes.len();
        nodes.push((ident.to_string(), lat, lon));
        node_ids.insert(ident.to_string(), id);
        adj.push(Vec::new());
        id
    };

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 10 {
            continue;
        }
        let (Ok(lat_a), Ok(lon_a), Ok(lat_b), Ok(lon_b)) = (
            parts[1].parse::<f64>(),
            parts[2].parse::<f64>(),
            parts[4].parse::<f64>(),
            parts[5].parse::<f64>(),
        ) else {
            continue;
        };
        if !(min_lat..=max_lat).contains(&lat_a)
            || !(min_lon..=max_lon).contains(&lon_a)
            || !(min_lat..=max_lat).contains(&lat_b)
            || !(min_lon..=max_lon).contains(&lon_b)
        {
            continue;
        }
        let a = get_or_insert(parts[0], lat_a, lon_a, &mut nodes, &mut node_ids, &mut adj);
        let b = get_or_insert(parts[3], lat_b, lon_b, &mut nodes, &mut node_ids, &mut adj);
        let dist = haversine_nm(lat_a, lon_a, lat_b, lon_b).max(0.5);
        let awy = parts[9].to_string();
        adj[a].push((b, dist, awy.clone()));
        adj[b].push((a, dist, awy));
    }

    if nodes.is_empty() {
        return Ok(Vec::new());
    }

    // Find nearest entry fix to start and exit fix to end
    let start_id = (0..nodes.len())
        .min_by(|&i, &j| {
            let di = haversine_nm(start_lat, start_lon, nodes[i].1, nodes[i].2);
            let dj = haversine_nm(start_lat, start_lon, nodes[j].1, nodes[j].2);
            di.partial_cmp(&dj).unwrap_or(Ordering::Equal)
        })
        .unwrap();
    let goal_id = (0..nodes.len())
        .min_by(|&i, &j| {
            let di = haversine_nm(end_lat, end_lon, nodes[i].1, nodes[i].2);
            let dj = haversine_nm(end_lat, end_lon, nodes[j].1, nodes[j].2);
            di.partial_cmp(&dj).unwrap_or(Ordering::Equal)
        })
        .unwrap();

    #[derive(Clone, Copy)]
    struct State {
        f: f64,
        g: f64,
        node: usize,
        hops: usize,
    }
    impl PartialEq for State {
        fn eq(&self, other: &Self) -> bool {
            self.f == other.f && self.node == other.node
        }
    }
    impl Eq for State {}
    impl Ord for State {
        fn cmp(&self, other: &Self) -> Ordering {
            other.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
        }
    }
    impl PartialOrd for State {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    let mut g_score = vec![f64::INFINITY; nodes.len()];
    let mut came_from: Vec<Option<(usize, String)>> = vec![None; nodes.len()];
    let mut heap = BinaryHeap::new();
    g_score[start_id] = 0.0;
    heap.push(State {
        f: haversine_nm(nodes[start_id].1, nodes[start_id].2, nodes[goal_id].1, nodes[goal_id].2),
        g: 0.0,
        node: start_id,
        hops: 0,
    });

    while let Some(cur) = heap.pop() {
        if cur.node == goal_id {
            break;
        }
        if cur.g > g_score[cur.node] + 1e-6 || cur.hops >= max_hops.max(2) {
            continue;
        }
        for (nxt, cost, awy) in &adj[cur.node] {
            let tentative = cur.g + *cost;
            if tentative < g_score[*nxt] {
                g_score[*nxt] = tentative;
                came_from[*nxt] = Some((cur.node, awy.clone()));
                let h = haversine_nm(nodes[*nxt].1, nodes[*nxt].2, nodes[goal_id].1, nodes[goal_id].2);
                heap.push(State {
                    f: tentative + h,
                    g: tentative,
                    node: *nxt,
                    hops: cur.hops + 1,
                });
            }
        }
    }

    if came_from[goal_id].is_none() && start_id != goal_id {
        return Ok(Vec::new());
    }

    let mut rev = Vec::new();
    let mut cur = goal_id;
    while let Some((prev, awy)) = &came_from[cur] {
        let (ident, lat, lon) = &nodes[cur];
        rev.push(AirwayRouteFix {
            ident: ident.clone(),
            lat_deg: *lat,
            lon_deg: *lon,
            via_airway: awy.clone(),
        });
        cur = *prev;
    }
    let (ident, lat, lon) = &nodes[start_id];
    rev.push(AirwayRouteFix {
        ident: ident.clone(),
        lat_deg: *lat,
        lon_deg: *lon,
        via_airway: "DCT".to_string(),
    });
    rev.reverse();
    Ok(rev)
}
