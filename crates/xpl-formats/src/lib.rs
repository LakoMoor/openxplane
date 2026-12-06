pub mod acf;
pub mod afl;
pub mod apt_dat;
pub mod awy_dat;
pub mod dsf;
pub mod fix_dat;
pub mod fms_plan;
pub mod library;
pub mod lights;
pub mod nav_dat;
pub mod obj8;
pub mod scenery_defs;

pub use acf::{
    AcfAircraft, AcfAttachedObj, AcfEngineSpec, AcfError, AcfFuelTank, AcfGear, AcfPanelInstrument,
    AcfWing, EngineKind, PanelShowCondition, PanelShowOp,
};
pub use afl::{AflError, Airfoil, AirfoilSample};
pub use apt_dat::{
    find_airport, search_airports, Airport, AirportBeacon, AirportGate, AirportWindsock,
    AptDatError, PaintedLine, Runway, TaxiEdge, TaxiNode, TaxiRoute, TaxiSign, TaxiwayPoly,
};
pub use awy_dat::{find_airways_for_fix, AirwaySegment, AwyDatError};
pub use dsf::{
    dsf_relative_path, find_overlay_dsfs, find_terrain_dsf, DemRaster, DsfError,
    DsfObjectPlacement, DsfPolygonPlacement, DsfRoadChain, DsfTile,
};
pub use fix_dat::{find_nearby_fixes, FixDatError, NavFix};
pub use fms_plan::{discover_fms_plans, parse_fms_plan, FmsPlan, FmsPlanWaypoint};
pub use library::SceneryLibrary;
pub use lights::{LightSpec, LightsCatalog};
pub use nav_dat::{find_nearby_navaids, haversine_nm_bearing, NavDatError, Navaid, NavaidKind};
pub use obj8::{Obj8Command, Obj8Error, Obj8Manipulator, Obj8Model, Obj8Vertex};
pub use scenery_defs::{FacadeDef, ForestDef, ForestTreeSpec, SceneryDefError};

use std::path::{Path, PathBuf};

/// Locate an airfoil file by searching the aircraft's `airfoils/` folder first,
/// then the global `<xplane_dir>/Airfoils/` directory (with fuzzy fallback on stem).
pub fn resolve_airfoil_path(
    xplane_dir: &Path,
    aircraft_dir: &Path,
    airfoil_filename: &str,
) -> Option<PathBuf> {
    if airfoil_filename.is_empty() {
        return None;
    }
    let candidates = [
        aircraft_dir.join("airfoils").join(airfoil_filename),
        aircraft_dir.join("Airfoils").join(airfoil_filename),
        xplane_dir.join("Airfoils").join(airfoil_filename),
    ];
    for c in &candidates {
        if c.is_file() {
            return Some(c.clone());
        }
    }
    // Fuzzy match on stem prefix (e.g. "NACA 2412.afl" -> "NACA 2412 (popular).afl")
    let stem = Path::new(airfoil_filename)
        .file_stem()
        .and_then(|s| s.to_str())?
        .to_ascii_lowercase();
    for dir in [aircraft_dir.join("airfoils"), xplane_dir.join("Airfoils")] {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    if name.to_ascii_lowercase().starts_with(&stem)
                        && name.to_ascii_lowercase().ends_with(".afl")
                    {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct DiscoveredAircraft {
    pub display_name: String,
    pub category: String,
    pub acf_path: PathBuf,
}

/// Scan `<xplane_dir>/Aircraft` (and `Extra Aircraft`) for all `.acf` files.
pub fn discover_aircraft(xplane_dir: &Path) -> Vec<DiscoveredAircraft> {
    let mut list = Vec::new();
    for root_name in ["Aircraft", "Extra Aircraft"] {
        let root = xplane_dir.join(root_name);
        if !root.is_dir() {
            continue;
        }
        collect_acf_recursive(&root, &root, &mut list);
    }
    list.sort_by(|a, b| a.display_name.cmp(&b.display_name));
    list
}

fn collect_acf_recursive(root: &Path, dir: &Path, out: &mut Vec<DiscoveredAircraft>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_acf_recursive(root, &p, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("acf"))
            .unwrap_or(false)
        {
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Aircraft")
                .replace('_', " ");
            let category = p
                .strip_prefix(root)
                .ok()
                .and_then(|rel| rel.components().next())
                .and_then(|c| c.as_os_str().to_str())
                .unwrap_or("Other")
                .to_string();
            out.push(DiscoveredAircraft {
                display_name: format!("{stem} ({category})"),
                category,
                acf_path: p,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn xplane_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
    }

    #[test]
    fn parse_real_naca_2412_airfoil() {
        let path = xplane_root().join("Airfoils/NACA 2412 (popular).afl");
        if !path.is_file() {
            return;
        }
        let afl = Airfoil::from_file(&path).expect("parse NACA 2412");
        assert!(afl.table.len() > 300);
        let (cl0, cd0, _cm0) = afl.sample(0.0);
        let (cl5, _cd5, _cm5) = afl.sample(5.0);
        // NACA 2412 has positive camber (Cl > 0 at 0 deg) and higher Cl at 5 deg
        assert!(cl0 > 0.1 && cl0 < 0.4, "unexpected cl0={cl0}");
        assert!(cl5 > cl0 + 0.3, "unexpected cl5={cl5}");
        assert!(cd0 > 0.0 && cd0 < 0.05, "unexpected cd0={cd0}");
    }

    #[test]
    fn parse_real_cessna_172sp_acf() {
        let path = xplane_root().join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if !path.is_file() {
            return;
        }
        let acf = AcfAircraft::from_file(&path).expect("parse Cessna 172SP.acf");
        assert!(acf.name.contains("Cessna 172"), "name={}", acf.name);
        assert!(acf.empty_mass_kg > 700.0 && acf.empty_mass_kg < 900.0);
        assert!(acf.wings.len() >= 4, "wings={}", acf.wings.len());
        assert!(acf.gears.len() >= 3, "gears={}", acf.gears.len());
        assert!(acf.attached_objs.len() >= 5, "objs={}", acf.attached_objs.len());
    }

    #[test]
    fn parse_real_cessna_fuse_obj8() {
        let path = xplane_root().join("Aircraft/General Aviation/Cessna 172SP/objects/fuse.obj");
        if !path.is_file() {
            return;
        }
        let obj = Obj8Model::from_file(&path).expect("parse fuse.obj");
        assert_eq!(obj.texture.as_deref(), Some("fuse.png"));
        assert_eq!(obj.vertices.len(), 2850);
        assert_eq!(obj.indices.len(), 10944);
        let draws = obj.evaluate_draws(|_| 0.0);
        assert!(!draws.is_empty());
    }

    #[test]
    fn parse_real_apt_dat_ksea() {
        let path = xplane_root().join("Resources/default scenery/default apt dat/Earth nav data/apt.dat");
        if !path.is_file() {
            return;
        }
        let ap = find_airport(&path, "KSEA").expect("find KSEA in apt.dat");
        assert_eq!(ap.icao, "KSEA");
        assert!(!ap.runways.is_empty());
    }

    #[test]
    fn parse_all_general_aviation_aircraft() {
        let ga_dir = xplane_root().join("Aircraft/General Aviation");
        if !ga_dir.is_dir() {
            return;
        }
        let all = discover_aircraft(&xplane_root());
        let ga: Vec<_> = all
            .into_iter()
            .filter(|a| a.category == "General Aviation")
            .collect();
        assert!(ga.len() >= 5, "expected >= 5 GA aircraft, found {}", ga.len());
        for entry in ga {
            let acf = AcfAircraft::from_file(&entry.acf_path)
                .unwrap_or_else(|e| panic!("failed to parse {:?}: {e}", entry.acf_path));
            assert!(acf.empty_mass_kg > 100.0, "bad mass for {}", acf.name);
            assert!(!acf.wings.is_empty(), "no wings for {}", acf.name);
        }
    }

    #[test]
    fn parse_real_ksea_dsf_terrain() {
        let Some((_path, tile)) = find_terrain_dsf(&xplane_root(), 47.449, -122.309) else {
            return;
        };
        let dem = tile.dem.as_ref().expect("KSEA DSF should have DEM");
        assert!(dem.width >= 100 && dem.height >= 100);
        // KSEA airport is ~131m MSL
        let ksea_elev = tile.sample_elevation_m(47.449, -122.309).unwrap();
        assert!(
            ksea_elev > 70.0 && ksea_elev < 200.0,
            "unexpected KSEA elevation: {ksea_elev}m"
        );
        // Puget Sound just west of KSEA is near sea level (0m)
        let sound_elev = tile.sample_elevation_m(47.45, -122.42).unwrap();
        assert!(
            sound_elev >= -5.0 && sound_elev < 15.0,
            "unexpected Puget Sound elevation: {sound_elev}m"
        );
    }

    #[test]
    fn parse_real_earth_nav_dat_sea() {
        let path = xplane_root().join("Resources/default data/earth_nav.dat");
        if !path.is_file() {
            return;
        }
        let navaids = find_nearby_navaids(&path, 47.449, -122.309, 25.0, 20)
            .expect("parse earth_nav.dat");
        assert!(!navaids.is_empty(), "expected navaids near KSEA");
        assert!(
            navaids.iter().any(|n| n.ident == "SEA" && n.kind == NavaidKind::Vor),
            "expected SEA VOR near KSEA"
        );
    }

    #[test]
    fn parse_real_cessna_cockpit_manipulators() {
        let path = xplane_root()
            .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP_cockpit.obj");
        if !path.is_file() {
            return;
        }
        let obj = Obj8Model::from_file(&path).expect("parse Cessna_172SP_cockpit.obj");
        let manips = obj.list_manipulators();
        assert!(
            manips.len() >= 15,
            "expected >= 15 cockpit manipulators, found {}",
            manips.len()
        );
        assert!(manips
            .iter()
            .any(|m| m.primary_dataref() == Some("sim/cockpit2/engine/actuators/throttle_ratio[0]")));
        assert!(manips
            .iter()
            .any(|m| m.primary_dataref() == Some("sim/cockpit2/switches/landing_lights_on")));
        let draws = obj.evaluate_draws_full(|_| 0.0);
        assert!(draws.first().map(|d| d.4).unwrap_or(false), "first TRIS in Cessna_172SP_cockpit.obj should have use_panel_tex=true, got {:?}", draws.first());
    }

    #[test]
    fn parse_real_panel_layouts_c172_and_b747() {
        let c172_path = xplane_root()
            .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
        if c172_path.is_file() {
            let acf = AcfAircraft::from_file(&c172_path).expect("parse C172SP");
            assert!(
                acf.panel_instruments.len() >= 30,
                "expected >= 30 PANEL_3D instruments in Cessna 172SP, got {}",
                acf.panel_instruments.len()
            );
            assert!(acf.panel_uses_3d_origin);
            assert!(acf.panel_instruments.iter().any(|i| i.kind == "alt_GA"));
            assert!(acf.panel_instruments.iter().any(|i| i.kind == "rad_navcom1_GA"));
        }

        let b747_path = xplane_root()
            .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if b747_path.is_file() {
            let acf = AcfAircraft::from_file(&b747_path).expect("parse B747-400");
            assert!(
                acf.panel_instruments.len() >= 30,
                "expected >= 30 PANEL_2D EFIS instruments in B747-400, got {}",
                acf.panel_instruments.len()
            );
            assert!(acf.panel_instruments.iter().any(|i| i.kind == "EFIS_horizon"));
            assert!(acf.panel_instruments.iter().any(|i| i.kind == "EFIS_airspeed"));
        }
    }

    #[test]
    fn parse_real_ksea_dsf_objects() {
        let path = xplane_root()
            .join("Custom Scenery/KSEA Demo Area/Earth nav data/+40-130/+47-123.dsf");
        if !path.is_file() {
            return;
        }
        let tile = DsfTile::from_file(&path).expect("parse KSEA Demo Area DSF");
        assert!(
            tile.object_defs.len() >= 10,
            "expected >= 10 OBJT defs, found {}",
            tile.object_defs.len()
        );
        assert!(
            !tile.placements.is_empty(),
            "expected 3D scenery object placements in KSEA Demo Area DSF"
        );
        let first = &tile.placements[0];
        assert!(first.lat_deg > 47.0 && first.lat_deg < 48.0, "lat={}", first.lat_deg);
        assert!(first.lon_deg > -123.0 && first.lon_deg < -122.0, "lon={}", first.lon_deg);
    }

    #[test]
    fn resolve_real_ksea_library_and_objects() {
        let root = xplane_root();
        if !root.join("Resources/default scenery").is_dir() {
            return;
        }
        let lib = SceneryLibrary::load(&root);
        assert!(lib.len() > 100, "expected >100 library entries, got {}", lib.len());

        let overlays = find_overlay_dsfs(&root, 47.449, -122.309);
        assert!(!overlays.is_empty(), "expected KSEA overlay DSF");
        let mut resolved = 0usize;
        for (pack_dir, tile) in &overlays {
            for pl in &tile.placements {
                if pl.object_path.to_ascii_lowercase().ends_with(".obj")
                    && lib.resolve(&pl.object_path, Some(pack_dir)).is_some()
                {
                    resolved += 1;
                }
            }
        }
        assert!(resolved >= 10, "expected >= 10 resolved 3D KSEA scenery .obj placements, got {resolved}");
    }

    #[test]
    fn parse_real_b747_jet_and_earth_fix_dat() {
        let root = xplane_root();
        let b747_path = root.join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if b747_path.is_file() {
            let acf = AcfAircraft::from_file(&b747_path).expect("parse B747-400 .acf");
            assert_eq!(acf.engine_kind, EngineKind::Jet);
            assert_eq!(acf.num_engines, 4);
            assert!(acf.max_thrust_lbf > 50_000.0, "thrust={}", acf.max_thrust_lbf);
            assert!(acf.has_retract_gear);
        }

        let fix_path = root.join("Resources/default data/earth_fix.dat");
        if fix_path.is_file() {
            let fixes = find_nearby_fixes(&fix_path, 47.449, -122.309, 25.0, 20)
                .expect("parse earth_fix.dat");
            assert!(fixes.len() >= 10, "expected >= 10 fixes near KSEA, got {}", fixes.len());
        }
    }

    #[test]
    fn parse_real_ksea_dsf_polygons_and_forests() {
        let root = xplane_root();
        let for_path = root.join("Resources/default scenery/1000 forests/broad_cld_wet.for");
        if for_path.is_file() {
            let fdef = ForestDef::from_file(&for_path).expect("parse .for");
            assert!(fdef.texture.is_some());
            assert!(!fdef.trees.is_empty(), "expected TREE entries in .for");
        }
        let fac_path = root.join("Resources/default scenery/1000 autogen/US/urban_high/objects/50x30x130scv0.fac");
        if fac_path.is_file() {
            let fac = FacadeDef::from_file(&fac_path).expect("parse .fac");
            assert!(fac.floors_max >= 1);
        }
        let ksea_area = root.join("Custom Scenery/KSEA Demo Area/Earth nav data/+40-130/+47-123.dsf");
        if ksea_area.is_file() {
            let tile = DsfTile::from_file(&ksea_area).expect("parse KSEA Demo Area DSF");
            assert!(
                !tile.polygon_defs.is_empty() && !tile.polygon_placements.is_empty(),
                "expected POLY defs ({}) and polygon placements ({}) in KSEA Demo Area DSF",
                tile.polygon_defs.len(),
                tile.polygon_placements.len()
            );
        }
    }

    #[test]
    fn parse_zibo_panel_show_conditions() {
        let zibo_path = xplane_root().join("Aircraft/Heavy Metal/B737-800X/b738.acf");
        if !zibo_path.is_file() {
            return;
        }
        let zibo = AcfAircraft::from_file(&zibo_path).expect("parse Zibo b738.acf");
        let cond_count = zibo
            .panel_instruments
            .iter()
            .filter(|i| !i.show_conditions.is_empty())
            .count();
        assert!(
            cond_count > 1000,
            "Zibo 737-800X should parse >1000 conditional SHOW_* instruments (got {cond_count})"
        );
    }

    #[test]
    fn parse_real_earth_awy_and_bell206_helicopter() {
        let root = xplane_root();
        let awy_path = root.join("Resources/default data/earth_awy.dat");
        if awy_path.is_file() {
            let segs = find_airways_for_fix(&awy_path, "SEA", 10).expect("parse earth_awy.dat");
            assert!(!segs.is_empty(), "expected airways through SEA VOR");
        }
        let bell_path = root.join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
        if bell_path.is_file() {
            let acf = AcfAircraft::from_file(&bell_path).expect("parse Bell 206");
            assert!(acf.is_helicopter, "Bell 206 should be detected as helicopter");
            assert_eq!(acf.engine_kind, EngineKind::Turboprop);
        }
    }

    #[test]
    fn parse_real_ksea_dsf_roads() {
        let terrain_dsf =
            xplane_root().join("Custom Scenery/KSEA Demo Terrain/Earth nav data/+40-130/+47-123.dsf");
        if !terrain_dsf.is_file() {
            return;
        }
        let tile = DsfTile::from_file(&terrain_dsf).expect("parse KSEA terrain DSF");
        assert!(
            tile.dem.is_some(),
            "expected DEM raster in KSEA Demo Terrain DSF"
        );
        // Verify road_chains field is populated without panicking
        let _ = tile.road_chains.len();
    }

    #[test]
    fn parse_obj8_named_and_custom_lights() {
        let wings_obj = xplane_root().join("Aircraft/General Aviation/Cessna 172SP/objects/wings.obj");
        if !wings_obj.is_file() {
            return;
        }
        let model = Obj8Model::from_file(&wings_obj).expect("parse Cessna 172SP wings.obj");
        let lights = model.evaluate_lights(|_| 1.0, 0.25);
        assert!(
            lights.len() >= 2,
            "expected at least left/right nav LIGHT_NAMED entries in wings.obj (got {})",
            lights.len()
        );
    }

    #[test]
    fn parse_real_ksea_apt_dat_v1000_markings_and_signs() {
        let apt_path = xplane_root().join("Resources/default scenery/default apt dat/Earth nav data/apt.dat");
        if !apt_path.is_file() {
            return;
        }
        let ap = find_airport(&apt_path, "KSEA").expect("find KSEA in apt.dat");
        assert!(
            !ap.linear_features.is_empty() || !ap.taxi_signs.is_empty() || !ap.windsocks.is_empty(),
            "expected KSEA apt.dat v1000 markings/signs/windsocks (lines={}, signs={}, windsocks={}, beacons={})",
            ap.linear_features.len(),
            ap.taxi_signs.len(),
            ap.windsocks.len(),
            ap.beacons.len()
        );
    }

    #[test]
    fn parse_real_xplane_lights_txt() {
        let cat = LightsCatalog::load_from_xplane(&xplane_root());
        if !xplane_root().join("Resources/bitmaps/world/lites/lights.txt").is_file() {
            return;
        }
        assert!(
            cat.len() > 200,
            "expected >200 X-Plane 10 lights.txt definitions (got {})",
            cat.len()
        );
        assert!(
            cat.get("headlight").is_some() || cat.get("airplane_beacon").is_some(),
            "expected standard X-Plane named lights in LightsCatalog"
        );
    }

    #[test]
    fn parse_real_ksea_apt_dat_taxi_network_and_astar() {
        let apt_path = xplane_root().join("Custom Scenery/KSEA Demo Area/Earth nav data/apt.dat");
        if !apt_path.is_file() {
            return;
        }
        let ap = find_airport(&apt_path, "KSEA").expect("find KSEA in KSEA Demo Area apt.dat");
        assert!(
            ap.taxi_nodes.len() > 100 && ap.taxi_edges.len() > 100,
            "expected >100 ATC taxi nodes & edges at KSEA (nodes={}, edges={})",
            ap.taxi_nodes.len(),
            ap.taxi_edges.len()
        );
        // Pick two nodes near opposite ends of KSEA and compute A* shortest taxi route
        let start = ap.taxi_nodes.first().unwrap().id;
        let goal = ap.taxi_nodes.last().unwrap().id;
        let route = ap
            .find_taxi_route(start, goal)
            .expect("expected valid A* taxi route across KSEA ATC network");
        assert!(
            route.node_ids.len() >= 2 && route.total_dist_m > 10.0,
            "expected multi-node A* taxi route (nodes={}, dist={:.1}m, names={:?})",
            route.node_ids.len(),
            route.total_dist_m,
            route.taxiway_names
        );
    }

    #[test]
    fn parse_real_acf_engines_tanks_twist_and_vspeeds() {
        let b747_path = xplane_root().join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
        if !b747_path.is_file() {
            return;
        }
        let acf = AcfAircraft::from_file(&b747_path).expect("parse B747-400");
        assert_eq!(acf.engine_specs.len(), 4, "B747-400 should parse 4 AcfEngineSpec entries");
        // Outer left engine 0 (~-21m) must sit further outboard than inner left engine 1 (~-11.9m)
        assert!(
            acf.engine_specs[0].pos_m.x.abs() > acf.engine_specs[1].pos_m.x.abs() + 5.0,
            "Outer B747 engine ({:.1}m) must be further outboard than inner ({:.1}m)",
            acf.engine_specs[0].pos_m.x,
            acf.engine_specs[1].pos_m.x
        );
        assert!(acf.vne_kts > 300.0 && acf.mmo > 0.80, "B747 Vne/Mmo limits should parse");
        assert!(!acf.fuel_tanks.is_empty(), "B747 fuel tanks should be populated");
        assert!(
            acf.wings.iter().all(|w| w.incidences_deg.len() == w.elements),
            "Every wing should have per-element incidence twist array"
        );
    }

    #[test]
    fn parse_simbrief_fms_v11_flight_plan() {
        let sample = "\
I
1100 Version
CYCLE 2401
ADEP KSEA
ADES KSFO
NUMENR 4
1 KSEA ADEP 433.000000 47.449000 -122.309306
3 SEA DRCT 5000.000000 47.435389 -122.309611
11 LMT J1 35000.000000 42.153167 -121.727528
1 KSFO ADES 13.000000 37.618806 -122.375417
";
        let plan = parse_fms_plan(sample).expect("parse SimBrief v11 .fms");
        assert_eq!(plan.version, 1100);
        assert_eq!(plan.dep_icao, "KSEA");
        assert_eq!(plan.dest_icao, "KSFO");
        assert_eq!(plan.waypoints.len(), 4);
        assert_eq!(plan.waypoints[2].ident, "LMT");
        assert!((plan.waypoints[2].alt_ft - 35000.0).abs() < 1.0);
    }
}
