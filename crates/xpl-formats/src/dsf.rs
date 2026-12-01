use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DsfError {
    #[error("failed to read DSF file: {0}")]
    Io(#[from] std::io::Error),
    #[error("7z decompression failed: {0}")]
    Decompress(String),
    #[error("invalid XPLNEDSF header or structure")]
    InvalidFormat,
}

#[derive(Debug, Clone)]
pub struct DemRaster {
    pub width: usize,
    pub height: usize,
    pub scale: f32,
    pub offset: f32,
    pub post_centric: bool,
    /// Elevation samples in meters, row-major south-to-north, west-to-east.
    pub elevations_m: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct DsfObjectPlacement {
    pub object_path: String,
    pub lon_deg: f64,
    pub lat_deg: f64,
    pub heading_deg: f32,
}

#[derive(Debug, Clone)]
pub struct DsfPolygonPlacement {
    pub def_path: String,
    /// Height in meters for `.fac` facades, or density/type param for `.for`/`.pol`
    pub param: u16,
    /// Closed rings of `(lat_deg, lon_deg)` coordinates (ring 0 = outer boundary)
    pub rings: Vec<Vec<(f64, f64)>>,
}

#[derive(Debug, Clone)]
pub struct DsfRoadChain {
    pub subtype: u8,
    /// Polyline of `(lat_deg, lon_deg)` road vertices
    pub points: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct DsfTile {
    pub west_deg: f64,
    pub east_deg: f64,
    pub south_deg: f64,
    pub north_deg: f64,
    pub properties: HashMap<String, String>,
    pub dem: Option<DemRaster>,
    pub object_defs: Vec<String>,
    pub placements: Vec<DsfObjectPlacement>,
    pub polygon_defs: Vec<String>,
    pub polygon_placements: Vec<DsfPolygonPlacement>,
    pub road_chains: Vec<DsfRoadChain>,
}

impl DsfTile {
    pub fn from_file(path: &Path) -> Result<Self, DsfError> {
        let raw = fs::read(path)?;
        let bytes = if raw.len() >= 6 && &raw[..6] == b"7z\xbc\xaf\x27\x1c" {
            decompress_7z_first_entry(&raw)?
        } else {
            raw
        };
        Self::parse(&bytes)
    }

    pub fn parse(data: &[u8]) -> Result<Self, DsfError> {
        if data.len() < 28 || &data[0..8] != b"XPLNEDSF" {
            return Err(DsfError::InvalidFormat);
        }
        let end = data.len().saturating_sub(16); // 16-byte MD5 footer
        let mut cursor = 12usize; // 8 magic + 4 version

        let mut properties = HashMap::new();
        let mut dem_info: Option<(u8, u16, usize, usize, f32, f32)> = None;
        let mut dem: Option<DemRaster> = None;
        let mut object_defs: Vec<String> = Vec::new();
        let mut polygon_defs: Vec<String> = Vec::new();
        let mut pools: Vec<Vec<[f64; 3]>> = Vec::new();
        let mut scales: Vec<Vec<(f32, f32)>> = Vec::new();
        let mut cmds_payload: Vec<u8> = Vec::new();

        while cursor + 8 <= end {
            let id = &data[cursor..cursor + 4];
            let len = u32::from_le_bytes(data[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
            if len < 8 || cursor + len > end {
                break;
            }
            let payload = &data[cursor + 8..cursor + len];

            match id {
                b"DAEH" => {
                    // HEAD container -> contains PORP (PROP)
                    parse_sub_atoms(payload, |sub_id, sub_payload| {
                        if sub_id == b"PORP" {
                            let parts: Vec<&str> = sub_payload
                                .split(|&b| b == 0)
                                .filter(|s| !s.is_empty())
                                .filter_map(|s| std::str::from_utf8(s).ok())
                                .collect();
                            for pair in parts.chunks_exact(2) {
                                properties.insert(pair[0].to_string(), pair[1].to_string());
                            }
                        }
                    });
                }
                b"SMED" => {
                    // DEMS container -> pairs of IMED (DEMI) and DMED (DEMD)
                    parse_sub_atoms(payload, |sub_id, sub_payload| {
                        if sub_id == b"IMED" && sub_payload.len() >= 20 {
                            let bpp = sub_payload[1];
                            let flags =
                                u16::from_le_bytes(sub_payload[2..4].try_into().unwrap());
                            let width =
                                u32::from_le_bytes(sub_payload[4..8].try_into().unwrap()) as usize;
                            let height =
                                u32::from_le_bytes(sub_payload[8..12].try_into().unwrap()) as usize;
                            let scale =
                                f32::from_le_bytes(sub_payload[12..16].try_into().unwrap());
                            let offset =
                                f32::from_le_bytes(sub_payload[16..20].try_into().unwrap());
                            dem_info = Some((bpp, flags, width, height, scale, offset));
                        } else if sub_id == b"DMED" && dem.is_none() {
                            if let Some((bpp, flags, width, height, scale, offset)) = dem_info {
                                if let Some(raster) =
                                    decode_dem_data(sub_payload, bpp, flags, width, height, scale, offset)
                                {
                                    dem = Some(raster);
                                }
                            }
                        }
                    });
                }
                b"NFED" => {
                    // DEFN container -> TJBO (OBJT) and YLOP (POLY) null-terminated paths
                    parse_sub_atoms(payload, |sub_id, sub_payload| {
                        if sub_id == b"TJBO" {
                            for s in sub_payload
                                .split(|&b| b == 0)
                                .filter(|s| !s.is_empty())
                                .filter_map(|s| std::str::from_utf8(s).ok())
                            {
                                object_defs.push(s.to_string());
                            }
                        } else if sub_id == b"YLOP" {
                            for s in sub_payload
                                .split(|&b| b == 0)
                                .filter(|s| !s.is_empty())
                                .filter_map(|s| std::str::from_utf8(s).ok())
                            {
                                polygon_defs.push(s.to_string());
                            }
                        }
                    });
                }
                b"DOEG" => {
                    // GEOD container -> LOOP (POOL) and LACS (SCAL)
                    parse_sub_atoms(payload, |sub_id, sub_payload| {
                        if sub_id == b"LOOP" {
                            pools.push(decode_pool_u16(sub_payload));
                        } else if sub_id == b"LACS" {
                            scales.push(decode_scal(sub_payload));
                        }
                    });
                }
                b"SDMC" => {
                    // CMDS atom
                    cmds_payload.extend_from_slice(payload);
                }
                _ => {}
            }

            cursor += len;
        }

        let west_deg = properties
            .get("sim/west")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let east_deg = properties
            .get("sim/east")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(west_deg + 1.0);
        let south_deg = properties
            .get("sim/south")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        let north_deg = properties
            .get("sim/north")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(south_deg + 1.0);

        let (placements, polygon_placements, road_chains) = decode_placements(
            &cmds_payload,
            &object_defs,
            &polygon_defs,
            &pools,
            &scales,
        );

        Ok(Self {
            west_deg,
            east_deg,
            south_deg,
            north_deg,
            properties,
            dem,
            object_defs,
            placements,
            polygon_defs,
            polygon_placements,
            road_chains,
        })
    }

    /// Bilinearly sample terrain elevation in meters at `(lat_deg, lon_deg)`.
    pub fn sample_elevation_m(&self, lat_deg: f64, lon_deg: f64) -> Option<f32> {
        let dem = self.dem.as_ref()?;
        if dem.width < 2 || dem.height < 2 {
            return None;
        }
        let u = ((lon_deg - self.west_deg) / (self.east_deg - self.west_deg)).clamp(0.0, 1.0);
        let v = ((lat_deg - self.south_deg) / (self.north_deg - self.south_deg)).clamp(0.0, 1.0);

        let fx = u * (dem.width - 1) as f64;
        let fy = v * (dem.height - 1) as f64;
        let x0 = (fx.floor() as usize).min(dem.width - 2);
        let y0 = (fy.floor() as usize).min(dem.height - 2);
        let tx = (fx - x0 as f64) as f32;
        let ty = (fy - y0 as f64) as f32;

        let e00 = dem.elevations_m[y0 * dem.width + x0];
        let e10 = dem.elevations_m[y0 * dem.width + (x0 + 1)];
        let e01 = dem.elevations_m[(y0 + 1) * dem.width + x0];
        let e11 = dem.elevations_m[(y0 + 1) * dem.width + (x0 + 1)];

        let a = e00 + (e10 - e00) * tx;
        let b = e01 + (e11 - e01) * tx;
        Some(a + (b - a) * ty)
    }
}

fn parse_sub_atoms<F: FnMut(&[u8], &[u8])>(data: &[u8], mut cb: F) {
    let mut cursor = 0usize;
    while cursor + 8 <= data.len() {
        let id = &data[cursor..cursor + 4];
        let len = u32::from_le_bytes(data[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        if len < 8 || cursor + len > data.len() {
            break;
        }
        cb(id, &data[cursor + 8..cursor + len]);
        cursor += len;
    }
}

fn decode_dem_data(
    payload: &[u8],
    bpp: u8,
    flags: u16,
    width: usize,
    height: usize,
    scale: f32,
    offset: f32,
) -> Option<DemRaster> {
    let count = width.checked_mul(height)?;
    let expected = count.checked_mul(bpp as usize)?;
    if payload.len() < expected || count == 0 {
        return None;
    }
    let data_type = flags & 0x03; // 0 = float, 1 = signed int, 2 = unsigned int
    let post_centric = (flags & 0x04) == 0;
    let mut elevations_m = Vec::with_capacity(count);

    match (bpp, data_type) {
        (2, 1) => {
            for chunk in payload[..expected].chunks_exact(2) {
                let raw = i16::from_le_bytes([chunk[0], chunk[1]]) as f32;
                elevations_m.push(raw * scale + offset);
            }
        }
        (2, 2) => {
            for chunk in payload[..expected].chunks_exact(2) {
                let raw = u16::from_le_bytes([chunk[0], chunk[1]]) as f32;
                elevations_m.push(raw * scale + offset);
            }
        }
        (4, 0) => {
            for chunk in payload[..expected].chunks_exact(4) {
                let raw = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                elevations_m.push(raw * scale + offset);
            }
        }
        (4, 1) => {
            for chunk in payload[..expected].chunks_exact(4) {
                let raw = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as f32;
                elevations_m.push(raw * scale + offset);
            }
        }
        (1, 2) => {
            for &b in &payload[..expected] {
                elevations_m.push((b as f32) * scale + offset);
            }
        }
        _ => return None,
    }

    Some(DemRaster {
        width,
        height,
        scale,
        offset,
        post_centric,
        elevations_m,
    })
}

fn decompress_7z_first_entry(archive_bytes: &[u8]) -> Result<Vec<u8>, DsfError> {
    let len = archive_bytes.len() as u64;
    let mut reader = sevenz_rust::SevenZReader::new(
        Cursor::new(archive_bytes),
        len,
        sevenz_rust::Password::empty(),
    )
    .map_err(|e| DsfError::Decompress(e.to_string()))?;

    let mut out = Vec::new();
    let mut extracted = false;
    reader
        .for_each_entries(|entry, r| {
            if !entry.is_directory() && !extracted {
                std::io::Read::read_to_end(r, &mut out)?;
                extracted = true;
            }
            Ok(!extracted)
        })
        .map_err(|e| DsfError::Decompress(e.to_string()))?;

    if !extracted {
        return Err(DsfError::Decompress("no file entry in 7z archive".into()));
    }
    Ok(out)
}

/// Format X-Plane DSF relative path like `+40-130/+47-123.dsf` for `(lat_deg, lon_deg)`.
pub fn dsf_relative_path(lat_deg: f64, lon_deg: f64) -> String {
    let lat = lat_deg.floor() as i32;
    let lon = lon_deg.floor() as i32;
    let lat10 = (lat_deg / 10.0).floor() as i32 * 10;
    let lon10 = (lon_deg / 10.0).floor() as i32 * 10;
    format!(
        "{:+03}{:+04}/{:+03}{:+04}.dsf",
        lat10, lon10, lat, lon
    )
}

/// Search `Custom Scenery` and `Global Scenery` for a `.dsf` tile containing a DEM raster
/// covering `(lat_deg, lon_deg)`.
pub fn find_terrain_dsf(xplane_dir: &Path, lat_deg: f64, lon_deg: f64) -> Option<(PathBuf, DsfTile)> {
    let rel = dsf_relative_path(lat_deg, lon_deg);
    let mut candidates = Vec::new();

    for root_name in ["Custom Scenery", "Global Scenery"] {
        let root = xplane_dir.join(root_name);
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let p = entry.path().join("Earth nav data").join(&rel);
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }

    // Prefer larger files first (terrain mesh tiles with DEM are multi-MB vs small overlay DSFs)
    candidates.sort_by_key(|p| {
        std::cmp::Reverse(fs::metadata(p).map(|m| m.len()).unwrap_or(0))
    });

    for path in candidates {
        if let Ok(tile) = DsfTile::from_file(&path) {
            if tile.dem.is_some() {
                return Some((path, tile));
            }
        }
    }
    None
}

/// Find all overlay `.dsf` tiles covering `(lat_deg, lon_deg)` that contain 3D object placements.
/// Returns `(pack_dir, dsf_tile)` pairs.
pub fn find_overlay_dsfs(xplane_dir: &Path, lat_deg: f64, lon_deg: f64) -> Vec<(PathBuf, DsfTile)> {
    let rel = dsf_relative_path(lat_deg, lon_deg);
    let mut results = Vec::new();
    let custom_root = xplane_dir.join("Custom Scenery");
    if let Ok(entries) = fs::read_dir(&custom_root) {
        let mut packs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        packs.sort();
        for pack_dir in packs {
            let dsf_path = pack_dir.join("Earth nav data").join(&rel);
            if !dsf_path.is_file() {
                continue;
            }
            // Skip multi-MB base terrain mesh DSFs when scanning for overlay buildings
            let file_len = fs::metadata(&dsf_path).map(|m| m.len()).unwrap_or(0);
            if file_len > 2_000_000 {
                continue;
            }
            if let Ok(tile) = DsfTile::from_file(&dsf_path) {
                if !tile.placements.is_empty() {
                    results.push((pack_dir, tile));
                }
            }
        }
    }
    results
}

fn decode_pool_u16(payload: &[u8]) -> Vec<[f64; 3]> {
    if payload.len() < 5 {
        return Vec::new();
    }
    let count = u32::from_le_bytes(payload[0..4].try_into().unwrap()) as usize;
    let planes = payload[4] as usize;
    if count == 0 || planes < 2 {
        return Vec::new();
    }
    let mut cols: Vec<Vec<u16>> = Vec::with_capacity(planes.min(3));
    let mut cur = 5usize;
    for p in 0..planes {
        if cur >= payload.len() {
            break;
        }
        let enc = payload[cur];
        cur += 1;
        let mut vals = Vec::with_capacity(count);
        match enc {
            0 | 1 => {
                // Raw u16 or Differenced u16
                if cur + count * 2 > payload.len() {
                    return Vec::new();
                }
                for _ in 0..count {
                    vals.push(u16::from_le_bytes([payload[cur], payload[cur + 1]]));
                    cur += 2;
                }
                if enc == 1 {
                    let mut acc: u16 = 0;
                    for v in &mut vals {
                        acc = acc.wrapping_add(*v);
                        *v = acc;
                    }
                }
            }
            2 | 3 => {
                // RLE (2) or Differenced RLE (3)
                while vals.len() < count && cur < payload.len() {
                    let run = payload[cur];
                    cur += 1;
                    if (run & 0x80) != 0 {
                        let rep = (run & 0x7f) as usize;
                        if cur + 2 > payload.len() {
                            return Vec::new();
                        }
                        let v = u16::from_le_bytes([payload[cur], payload[cur + 1]]);
                        cur += 2;
                        for _ in 0..rep {
                            if vals.len() < count {
                                vals.push(v);
                            }
                        }
                    } else {
                        let lit = run as usize;
                        if cur + lit * 2 > payload.len() {
                            return Vec::new();
                        }
                        for _ in 0..lit {
                            let v = u16::from_le_bytes([payload[cur], payload[cur + 1]]);
                            cur += 2;
                            if vals.len() < count {
                                vals.push(v);
                            }
                        }
                    }
                }
                if enc == 3 {
                    let mut acc: u16 = 0;
                    for v in &mut vals {
                        acc = acc.wrapping_add(*v);
                        *v = acc;
                    }
                }
            }
            _ => return Vec::new(),
        }
        if p < 3 {
            cols.push(vals);
        }
    }
    if cols.len() < 2 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let x = cols[0][i] as f64 / 65535.0;
        let y = cols[1][i] as f64 / 65535.0;
        let z = if cols.len() >= 3 {
            cols[2][i] as f64 / 65535.0
        } else {
            0.0
        };
        out.push([x, y, z]);
    }
    out
}

fn decode_scal(payload: &[u8]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for chunk in payload.chunks_exact(8) {
        let mul = f32::from_le_bytes(chunk[0..4].try_into().unwrap());
        let off = f32::from_le_bytes(chunk[4..8].try_into().unwrap());
        out.push((mul, off));
    }
    out
}

fn decode_placements(
    cmds: &[u8],
    object_defs: &[String],
    polygon_defs: &[String],
    pools: &[Vec<[f64; 3]>],
    scales: &[Vec<(f32, f32)>],
) -> (Vec<DsfObjectPlacement>, Vec<DsfPolygonPlacement>, Vec<DsfRoadChain>) {
    let mut out = Vec::new();
    let mut polys = Vec::new();
    let mut roads = Vec::new();
    if cmds.is_empty() || pools.is_empty() {
        return (out, polys, roads);
    }
    let mut cur = 0usize;
    let mut pool_idx = 0usize;
    let mut def_idx = 0usize;
    let mut road_subtype = 0u8;

    let read_u8 = |c: &mut usize| -> Option<u8> {
        let v = *cmds.get(*c)?;
        *c += 1;
        Some(v)
    };
    let read_u16 = |c: &mut usize| -> Option<u16> {
        if *c + 2 > cmds.len() {
            return None;
        }
        let v = u16::from_le_bytes([cmds[*c], cmds[*c + 1]]);
        *c += 2;
        Some(v)
    };
    let read_u32 = |c: &mut usize| -> Option<u32> {
        if *c + 4 > cmds.len() {
            return None;
        }
        let v = u32::from_le_bytes(cmds[*c..*c + 4].try_into().unwrap());
        *c += 4;
        Some(v)
    };

    let sample_latlon = |p_idx: usize, pt_idx: usize| -> Option<(f64, f64)> {
        let pool = pools.get(p_idx)?;
        let norm = pool.get(pt_idx)?;
        let sc = scales.get(p_idx);
        let (mx, ox) = sc.and_then(|s| s.first()).copied().unwrap_or((1.0, 0.0));
        let (my, oy) = sc.and_then(|s| s.get(1)).copied().unwrap_or((1.0, 0.0));
        let lon = norm[0] * (mx as f64) + (ox as f64);
        let lat = norm[1] * (my as f64) + (oy as f64);
        Some((lat, lon))
    };

    let mut push_obj = |p_idx: usize, pt_idx: usize, d_idx: usize| {
        let (Some(def), Some(pool)) = (object_defs.get(d_idx), pools.get(p_idx)) else {
            return;
        };
        let Some(norm) = pool.get(pt_idx) else {
            return;
        };
        let sc = scales.get(p_idx);
        let (mx, ox) = sc.and_then(|s| s.first()).copied().unwrap_or((1.0, 0.0));
        let (my, oy) = sc.and_then(|s| s.get(1)).copied().unwrap_or((1.0, 0.0));
        let (mz, oz) = sc.and_then(|s| s.get(2)).copied().unwrap_or((360.0, 0.0));
        out.push(DsfObjectPlacement {
            object_path: def.clone(),
            lon_deg: norm[0] * (mx as f64) + (ox as f64),
            lat_deg: norm[1] * (my as f64) + (oy as f64),
            heading_deg: (norm[2] as f32) * mz + oz,
        });
    };

    let mut push_poly = |d_idx: usize, param: u16, rings: Vec<Vec<(f64, f64)>>| {
        let Some(def) = polygon_defs.get(d_idx) else {
            return;
        };
        if rings.first().is_some_and(|r| r.len() >= 3) {
            polys.push(DsfPolygonPlacement {
                def_path: def.clone(),
                param,
                rings,
            });
        }
    };

    while let Some(op) = read_u8(&mut cur) {
        match op {
            1 => {
                if let Some(p) = read_u16(&mut cur) {
                    pool_idx = p as usize;
                }
            }
            2 => {
                let _ = read_u32(&mut cur);
            }
            3 => {
                if let Some(d) = read_u8(&mut cur) {
                    def_idx = d as usize;
                }
            }
            4 => {
                if let Some(d) = read_u16(&mut cur) {
                    def_idx = d as usize;
                }
            }
            5 => {
                if let Some(d) = read_u32(&mut cur) {
                    def_idx = d as usize;
                }
            }
            6 => {
                if let Some(st) = read_u8(&mut cur) {
                    road_subtype = st;
                }
            }
            7 => {
                if let Some(idx) = read_u16(&mut cur) {
                    push_obj(pool_idx, idx as usize, def_idx);
                }
            }
            8 => {
                if let (Some(a), Some(b)) = (read_u16(&mut cur), read_u16(&mut cur)) {
                    for idx in a..b {
                        push_obj(pool_idx, idx as usize, def_idx);
                    }
                }
            }
            9 => {
                // dsf_Cmd_NetworkChain (u8 count, u16 * count)
                if let Some(cnt) = read_u8(&mut cur) {
                    let mut pts = Vec::with_capacity(cnt as usize);
                    for _ in 0..cnt {
                        if let Some(idx) = read_u16(&mut cur) {
                            if let Some(ll) = sample_latlon(pool_idx, idx as usize) {
                                pts.push(ll);
                            }
                        }
                    }
                    if pts.len() >= 2 {
                        roads.push(DsfRoadChain {
                            subtype: road_subtype,
                            points: pts,
                        });
                    }
                }
            }
            10 => {
                // dsf_Cmd_NetworkChainRange (u16 start, u16 end)
                if let (Some(a), Some(b)) = (read_u16(&mut cur), read_u16(&mut cur)) {
                    let mut pts = Vec::new();
                    for idx in a..b {
                        if let Some(ll) = sample_latlon(pool_idx, idx as usize) {
                            pts.push(ll);
                        }
                    }
                    if pts.len() >= 2 {
                        roads.push(DsfRoadChain {
                            subtype: road_subtype,
                            points: pts,
                        });
                    }
                }
            }
            11 => {
                if let Some(cnt) = read_u8(&mut cur) {
                    cur = cur.saturating_add(cnt as usize * 4);
                }
            }
            12 => {
                // dsf_Cmd_Polygon (u16 param, u8 count, u16 * count)
                if let (Some(param), Some(cnt)) = (read_u16(&mut cur), read_u8(&mut cur)) {
                    let mut ring = Vec::with_capacity(cnt as usize);
                    for _ in 0..cnt {
                        if let Some(idx) = read_u16(&mut cur) {
                            if let Some(ll) = sample_latlon(pool_idx, idx as usize) {
                                ring.push(ll);
                            }
                        }
                    }
                    push_poly(def_idx, param, vec![ring]);
                }
            }
            13 => {
                // dsf_Cmd_PolygonRange (u16 param, u16 start, u16 end)
                if let (Some(param), Some(a), Some(b)) =
                    (read_u16(&mut cur), read_u16(&mut cur), read_u16(&mut cur))
                {
                    let mut ring = Vec::new();
                    for idx in a..b {
                        if let Some(ll) = sample_latlon(pool_idx, idx as usize) {
                            ring.push(ll);
                        }
                    }
                    push_poly(def_idx, param, vec![ring]);
                }
            }
            14 => {
                // dsf_Cmd_NestedPolygon (u16 param, u8 rings, [u8 cnt, u16*cnt]...)
                if let (Some(param), Some(n_rings)) = (read_u16(&mut cur), read_u8(&mut cur)) {
                    let mut rings = Vec::with_capacity(n_rings as usize);
                    for _ in 0..n_rings {
                        if let Some(cnt) = read_u8(&mut cur) {
                            let mut ring = Vec::with_capacity(cnt as usize);
                            for _ in 0..cnt {
                                if let Some(idx) = read_u16(&mut cur) {
                                    if let Some(ll) = sample_latlon(pool_idx, idx as usize) {
                                        ring.push(ll);
                                    }
                                }
                            }
                            rings.push(ring);
                        }
                    }
                    push_poly(def_idx, param, rings);
                }
            }
            15 => {
                // dsf_Cmd_NestedPolygonRange (u16 param, u8 rings, u16*(rings+1))
                if let (Some(param), Some(n_rings)) = (read_u16(&mut cur), read_u8(&mut cur)) {
                    let mut bounds = Vec::with_capacity(n_rings as usize + 1);
                    for _ in 0..=(n_rings as usize) {
                        if let Some(v) = read_u16(&mut cur) {
                            bounds.push(v);
                        }
                    }
                    let mut rings = Vec::with_capacity(n_rings as usize);
                    for w in bounds.windows(2) {
                        let mut ring = Vec::new();
                        for idx in w[0]..w[1] {
                            if let Some(ll) = sample_latlon(pool_idx, idx as usize) {
                                ring.push(ll);
                            }
                        }
                        rings.push(ring);
                    }
                    push_poly(def_idx, param, rings);
                }
            }
            32 => {
                if let Some(n) = read_u8(&mut cur) {
                    cur = cur.saturating_add(n as usize);
                }
            }
            33 => {
                if let Some(n) = read_u16(&mut cur) {
                    cur = cur.saturating_add(n as usize);
                }
            }
            34 => {
                if let Some(n) = read_u32(&mut cur) {
                    cur = cur.saturating_add(n as usize);
                }
            }
            _ => break,
        }
    }
    (out, polys, roads)
}
