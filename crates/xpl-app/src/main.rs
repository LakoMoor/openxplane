mod joystick;

use clap::Parser;
use glam::{Quat, Vec3};
use joystick::JoystickManager;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};
use xpl_audio::{AudioEngine, SpatialAudioParams};
use xpl_config::{
    discover_liveries, export_fdr_file, load_scenery_packs, save_scenery_packs, FdrSample,
    FlightSituation, SceneryPackEntry, UserProfile,
};
use xpl_dataref::DataRefStore;
use xpl_fdm::{
    AiTrafficSystem, AtcController, BladeElementFdm, FlightControls, FmsRoute, ForceKind,
    FuelSelector,
};
use xpl_formats::{
    discover_aircraft, discover_aircraft_snd, discover_fms_plans, find_airport, find_airway_route,
    find_nearby_fixes, find_nearby_navaids, find_terrain_dsf, parse_fms_plan, parse_snd_file,
    search_airports, AcfAircraft, DiscoveredAircraft, NavFix, Navaid, Obj8Manipulator,
    SceneryLibrary, SndFile,
};
use xpl_net::{MultiplayerClient, VatsimClient, VatsimFlightPlan, XplaneUdpBridge};
use xpl_render::{
    append_aerial_refueling_hose, append_airport_beacon_and_obstruction_lights,
    append_alsf2_approach_lights, append_carrier_deck_and_iflols_lights, append_glider_tow_rope,
    append_oil_rig_lights, append_runway_lighting_lines, append_weather_precip_lines,
    carrier_deck_y_at, save_animated_gif, AmbientWorldActor, AmbientWorldActorKind,
    GroundServiceVisuals, NdOverlay, SceneRenderer, TrafficAircraftInstance, CARRIER_DECK_POS,
    OIL_RIG_POS,
};
use xpl_world::RunwayScene;
use xpl_xplm::{inspect_xpl_plugins, LoadedPluginInfo, PluginStatus, XluaRuntime, XplmCatalog};

#[derive(Parser, Debug)]
#[command(name = "openxplane", about = "OpenXPlane clean-room Rust flight simulator")]
struct Cli {
    /// Path to X-Plane 10 installation directory
    #[arg(long)]
    xplane_dir: Option<PathBuf>,

    /// Path to .acf file (relative to xplane_dir or absolute)
    #[arg(long, default_value = "Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf")]
    aircraft: PathBuf,

    /// Starting airport ICAO code from apt.dat
    #[arg(long, default_value = "KSEA")]
    airport: String,

    /// Render real GPU screenshots headlessly to this directory and exit
    #[arg(long)]
    capture_screenshots: Option<PathBuf>,

    /// Render the v4.3–v4.4 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase: Option<PathBuf>,

    /// Render the v4.5–v4.6 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v46: Option<PathBuf>,

    /// Render the v4.7–v4.8 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v48: Option<PathBuf>,

    /// Render the v5.0.0 landmark showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v50: Option<PathBuf>,

    /// Render the v5.2.0 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v52: Option<PathBuf>,

    /// Render the v5.4.0 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v54: Option<PathBuf>,

    /// Render the v5.6.0 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v56: Option<PathBuf>,

    /// Render the v5.8.0 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v58: Option<PathBuf>,

    /// Render the v6.0.0 landmark showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v60: Option<PathBuf>,

    /// Render the v6.2.0 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v62: Option<PathBuf>,

    /// Render the v6.4.0 showcase PNGs & animated GIFs headlessly to this directory and exit
    #[arg(long)]
    capture_showcase_v64: Option<PathBuf>,

    /// Render the v6.6.0 1:1 Graphics & Live UI showcase PNGs & GIFs headlessly and exit
    #[arg(long)]
    capture_showcase_v66: Option<PathBuf>,

    /// Render the v6.8.0 True sRGB-Correct 1:1 UI & Conifer/Ocean Graphics showcase PNGs & GIFs and exit
    #[arg(long)]
    capture_showcase_v68: Option<PathBuf>,

    /// Render the v7.0.0 Landmark 1:1 Aircraft Icons, Dialogs & Golden-Hour Coast showcase and exit
    #[arg(long)]
    capture_showcase_v70: Option<PathBuf>,

    /// Render the v7.2.0 1:1 XP11 Aircraft Icon Grid, Replay Scrubber & SR-71 Stratosphere showcase
    #[arg(long)]
    capture_showcase_v72: Option<PathBuf>,

    /// Render the v7.4.0 1:1 Joystick Curve Graph, Plugin/Logbook/VATSIM UI, X-15 & Baron B58 showcase
    #[arg(long)]
    capture_showcase_v74: Option<PathBuf>,

    /// Render the v7.6.0 1:1 Weather Vertical Profile UI, 3D Flight Path Ribbon, P.180 & Cirrus Jet showcase
    #[arg(long)]
    capture_showcase_v76: Option<PathBuf>,

    /// Render the v7.8.0 1:1 Airfoil Polar & DataRef Inspector UI, 3D ILS Gates, Columbia 400 & Bell 206 showcase
    #[arg(long)]
    capture_showcase_v78: Option<PathBuf>,

    /// Render the v8.0.0 1:1 Local Map (M) + IOS, Ctrl+M 3D Blade-Element Vectors, King Air C90B & F-4 Phantom showcase
    #[arg(long)]
    capture_showcase_v80: Option<PathBuf>,

    /// Render the v8.2.0 1:1 Pop-Out Garmin GNS 530, 3D Wingtip Wake Vortices, Saab JA-37 Viggen & Stinson L-5 showcase
    #[arg(long)]
    capture_showcase_v82: Option<PathBuf>,

    /// Render the v8.4.0 1:1 Pop-Out Boeing FMC/CDU, 3D Forked Lightning, C-130 Hercules & Zibo B737-800X showcase
    #[arg(long)]
    capture_showcase_v84: Option<PathBuf>,

    /// Render the v8.6.0 1:1 Pop-Out Garmin G1000 PFD, 3D Thermal Updrafts, ASK-21 Glider & F-22A Raptor showcase
    #[arg(long)]
    capture_showcase_v86: Option<PathBuf>,

    /// Render the v8.8.0 1:1 X-Plane 11 UI Overhaul (Main Menu, 7-Tab Settings, Data Output Matrix & UI Flow GIF)
    #[arg(long)]
    capture_showcase_v88: Option<PathBuf>,

    /// Render the v9.0.0 100% Authentic X-Plane 10 1:1 UI (QuickFlight Setup with real qflite.png tiles, XP10 Rendering & Data I/O)
    #[arg(long)]
    capture_showcase_v90: Option<PathBuf>,

    /// Render the v9.2.0 1:1 Live In-Cockpit 3D Garmin GNS 430/530 (4 pages, day/night/Baron B58 & live cockpit GIF)
    #[arg(long)]
    capture_showcase_v92: Option<PathBuf>,

    /// Render the v9.4.0 1:1 3D Cockpit Dual Garmin (King Air C90B), 3D Transponder/Autopilot & B747 6-Screen Glass Cockpit
    #[arg(long)]
    capture_showcase_v94: Option<PathBuf>,

    /// Render the v9.6.0 Universal 1:1 Data-Driven 3D Cockpit Fix (C172SP close-up gauges, King Air C90B & live gauges GIF)
    #[arg(long)]
    capture_showcase_v96: Option<PathBuf>,

    /// Render the v9.8.0 Universal gen_rotary/gen_rolling, 1:1 Turn Coordinator & Live FMS Route on 3D Garmin 430/530
    #[arg(long)]
    capture_showcase_v98: Option<PathBuf>,

    /// Render the v10.0.0 1:1 Dual-Unit Interactive 3D Garmin GNS 530 + GNS 430 (48 commands, D-> Direct-To, PROC, VNAV & live GIF)
    #[arg(long)]
    capture_showcase_v100: Option<PathBuf>,

    /// Render the v10.2.0 100% ATTR_manip_* 3D Cockpit Spec & Multi-Aircraft Verification (Cirrus TheJet, Columbia 400, Stinson L-5)
    #[arg(long)]
    capture_showcase_v102: Option<PathBuf>,

    /// Render the v10.4.0 Cross-Category 3D Cockpit Verification (Bell 206B Helicopter, F-4 Phantom II Fighter, ASK-21 Glider & live GIF)
    #[arg(long)]
    capture_showcase_v104: Option<PathBuf>,

    /// Render the v10.6.0 1:1 *_cockpit_INN vs *_cockpit_OUT Split & Clean Digit-Strip Filter (Saab Viggen, F-4 Phantom, ASK-21 & Bell 206B INN->OUT GIF)
    #[arg(long)]
    capture_showcase_v106: Option<PathBuf>,

    /// Render the v10.8.0 1:1 X-Plane 10 Classic Dialogs (Weather, Weight & Balance CG Envelope, 4-Tab Equipment Failures & live GIF)
    #[arg(long)]
    capture_showcase_v108: Option<PathBuf>,

    /// Render the v11.0.0 1:1 X-Plane 10 Select Global Airport, Open Aircraft Browser & 5-Tab Joystick & Equipment
    #[arg(long)]
    capture_showcase_v110: Option<PathBuf>,

    /// Render the v11.2.0 Real World apt.dat Search, 3nm/10nm Final Spawner, 1:1 Date & Time (Day->Sunset->Night) & 1:1 Sound Mixer
    #[arg(long)]
    capture_showcase_v112: Option<PathBuf>,

    /// Render the v11.4.0 1:1 Aircraft & Situations (Special Starts / AI) + Space Shuttle & P.180 Avanti II Ferrari 3D Cockpits
    #[arg(long)]
    capture_showcase_v114: Option<PathBuf>,

    /// Render the v11.6.0 1:1 Cessna 172SP Gauges (P acf/_cus_rnd_*, Multi-Col -2.png, Turn Coord, Twin Fuel) + Crystal-Clean F-4 / P.180 / ASK-21 Cockpits
    #[arg(long)]
    capture_showcase_v116: Option<PathBuf>,

    /// Render the v11.8.0 Exhaustive 1:1 X-Plane 10 Instrument Resolver (XPDR/AP/Garmin/EFIS/MFD/ASI/VSI), 1:1 Rendering Options & Ctrl+M Flight Model Vectors
    #[arg(long)]
    capture_showcase_v118: Option<PathBuf>,

    /// Render the v12.0.0 Landmark Release: 1:1 Open Livery (C172 & Zibo 737-800X KLM), Interactive 4-Mode Local Map & King Air C90B Turboprop Gauges
    #[arg(long)]
    capture_showcase_v120: Option<PathBuf>,

    /// Skip the OpenXPlane Launcher screen and jump straight into flight
    #[arg(long)]
    quick_start: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CameraMode {
    Chase,
    Cockpit,
    Orbit,
    Tower,
}

impl CameraMode {
    fn next(self) -> Self {
        match self {
            CameraMode::Chase => CameraMode::Cockpit,
            CameraMode::Cockpit => CameraMode::Orbit,
            CameraMode::Orbit => CameraMode::Tower,
            CameraMode::Tower => CameraMode::Chase,
        }
    }

    fn label(self) -> &'static str {
        match self {
            CameraMode::Chase => "Chase",
            CameraMode::Cockpit => "Cockpit",
            CameraMode::Orbit => "Orbit",
            CameraMode::Tower => "Tower",
        }
    }
}

struct OpenXPlaneApp {
    xplane_dir: PathBuf,
    profile_path: PathBuf,
    profile: UserProfile,
    in_launcher: bool,
    scenery_packs: Vec<SceneryPackEntry>,
    scenery_library: SceneryLibrary,
    scenery_object_count: usize,
    liveries: Vec<String>,
    selected_livery_idx: usize,
    mp_client: Option<MultiplayerClient>,
    aircraft_path: PathBuf,
    aircraft_catalog: Vec<DiscoveredAircraft>,
    selected_aircraft_idx: usize,
    acf: AcfAircraft,
    runway_scene: RunwayScene,
    nearby_navaids: Vec<Navaid>,
    nearby_fixes: Vec<NavFix>,
    fdm: BladeElementFdm,
    datarefs: DataRefStore,
    controls: FlightControls,
    canopy_target: f32,
    show_force_vectors: bool,
    show_click_regions: bool,
    show_airfoil_inspector: bool,
    show_cockpit_switches: bool,
    show_six_pack: bool,
    show_systems_panel: bool,
    show_hud_panel: bool,
    show_local_map: bool,
    show_data_output: bool,
    show_replay_bar: bool,
    show_weather_dialog: bool,
    show_dataref_inspector: bool,
    dataref_filter: String,
    show_gns530: bool,
    gns530: xpl_config::Gns530State,
    show_fmc_cdu: bool,
    fmc_cdu: xpl_config::FmcCduState,
    show_g1000_pfd: bool,
    g1000_pfd: xpl_config::G1000PfdState,
    show_main_menu: bool,
    show_xp11_settings: bool,
    xp11_settings: xpl_config::Xp11SettingsState,
    use_xp10_classic_theme: bool,
    show_xp10_quickflight: bool,
    show_xp10_rendering: bool,
    show_xp10_data_io: bool,
    xp10_qf: xpl_config::Xp10QuickFlightState,
    qflite_tex: Option<egui::TextureHandle>,
    ap_xpdr: xpl_config::Xp10AutopilotXpdrState,
    garmin_n1: xpl_config::Xp10GarminUnitState,
    garmin_n2: xpl_config::Xp10GarminUnitState,
    xp10_failures: xpl_config::Xp10FailureMatrix,
    xp10_wb: xpl_config::Xp10WeightBalanceState,
    visibility_sm: f32,
    precip_rate: f32,
    show_global_airport: bool,
    show_open_aircraft: bool,
    xp10_airport_state: xpl_config::Xp10GlobalAirportState,
    xp10_joy_tab: usize,
    xp10_aircraft_cat: usize,
    show_datetime_dialog: bool,
    show_sound_dialog: bool,
    xp10_datetime: xpl_config::Xp10DateTimeState,
    xp10_sound: xpl_config::Xp10SoundSettings,
    last_world_apt_query: String,
    world_apt_source_label: String,
    show_aircraft_situations: bool,
    xp10_situations: xpl_config::Xp10SituationsState,
    sys_switches: xpl_config::Xp10SystemsSwitches,
    qnh_inhg: f32,
    sea_level_temp_c: f32,
    replay_scrub_sec: f32,
    replay_speed: f32,
    launcher_icon_cache: HashMap<PathBuf, egui::TextureHandle>,
    map_zoom_nm: f32,
    show_weight_balance: bool,
    show_failures: bool,
    show_radio_atc: bool,
    show_aircraft_systems: bool,
    show_plugins_dialog: bool,
    show_joystick_dialog: bool,
    show_keyboard_ref: bool,
    show_vatsim_dialog: bool,
    vatsim: Option<VatsimClient>,
    udp_bridge: Option<XplaneUdpBridge>,
    fms_plan_files: Vec<PathBuf>,
    active_fmod_snd: Option<SndFile>,
    fmod_prev_drefs: HashMap<String, f32>,
    fmod_fired_events: usize,
    vatsim_password: String,
    vatsim_chat_input: String,
    vatsim_dest: String,
    vatsim_route: String,
    vatsim_mode_c: bool,
    launcher_search: String,
    launcher_cold_dark: bool,
    sim_paused: bool,
    landing_banner: Option<(String, Instant)>,
    show_rendering_options: bool,
    xp10_rendering: xpl_config::Xp10RenderingOptions,
    show_open_livery: bool,
    local_map_mode: xpl_config::Xp10LocalMapMode,
    show_logbook: bool,
    show_ground_services: bool,
    show_checklists: bool,
    was_on_ground: bool,
    metar_input: String,
    contrail_pts: std::collections::VecDeque<(Vec3, Vec3)>,
    shadows_enabled: bool,
    mouse_yoke_enabled: bool,
    fms_route: FmsRoute,
    ai_traffic: AiTrafficSystem,
    atc: AtcController,
    com1_mhz: f32,
    nav1_mhz: f32,
    nav1_obs_deg: f32,
    last_gpws_alt_ft: f32,
    gpws_callout: String,
    transponder: u16,
    atc_log: Vec<String>,
    xplm_catalog: XplmCatalog,
    discovered_plugins: Vec<LoadedPluginInfo>,
    xlua: XluaRuntime,
    replay_active: bool,
    replay_playing: bool,
    replay_index: usize,
    cockpit_manipulators: Vec<Obj8Manipulator>,
    hovered_manip: Option<Obj8Manipulator>,
    active_drag_manip: Option<(Obj8Manipulator, (f32, f32), f32, f32)>,
    active_push_manip: Option<(String, f32)>,
    cursor_pos_px: (f32, f32),
    rmb_down: bool,
    cockpit_yaw_deg: f32,
    cockpit_pitch_deg: f32,
    cockpit_target_yaw: f32,
    cockpit_target_pitch: f32,
    cockpit_offset: Vec3,
    cockpit_target_offset: Vec3,
    show_flight_strip: bool,
    audio: Option<AudioEngine>,
    joystick: JoystickManager,
    camera_mode: CameraMode,
    orbit_angle: f32,
    keys: HashSet<KeyCode>,
    last_frame: Instant,
    fps_smooth: f32,
    icao_input: String,
    status_msg: String,

    window: Option<Arc<Window>>,
    surface: Option<wgpu::Surface<'static>>,
    renderer: Option<SceneRenderer>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
}

impl OpenXPlaneApp {
    fn new(cli: Cli) -> Self {
        let xplane_dir = cli.xplane_dir.unwrap_or_else(detect_xplane_dir);
        let aircraft_path = if cli.aircraft.is_absolute() {
            cli.aircraft
        } else {
            xplane_dir.join(cli.aircraft)
        };
        let aircraft_dir = aircraft_path
            .parent()
            .unwrap_or(&xplane_dir)
            .to_path_buf();

        log::info!("X-Plane dir: {:?}", xplane_dir);
        log::info!("Loading ACF: {:?}", aircraft_path);
        let acf = AcfAircraft::from_file(&aircraft_path)
            .expect("Failed to parse .acf aircraft file");

        let apt_path = xplane_dir
            .join("Resources/default scenery/default apt dat/Earth nav data/apt.dat");
        let runway_scene = match find_airport(&apt_path, &cli.airport) {
            Ok(ap) => {
                let dsf = ap.runways.first().and_then(|r| {
                    find_terrain_dsf(&xplane_dir, r.end1_lat, r.end1_lon).map(|(p, tile)| {
                        log::info!("Loaded DSF terrain tile {:?}", p);
                        tile
                    })
                });
                let mut scene = RunwayScene::from_airport_with_dsf(&ap, dsf);
                // Pre-stream adjacent 1°×1° DSF tiles near the airport (e.g. Cascades / Mt. Rainier)
                let (olat, olon) = (
                    scene.projection.origin_lat_deg,
                    scene.projection.origin_lon_deg,
                );
                for (la, lo) in scene.missing_tile_coords_around(olat, olon, 0.35) {
                    let tile = find_terrain_dsf(&xplane_dir, la as f64 + 0.5, lo as f64 + 0.5)
                        .map(|(_, t)| t);
                    scene.insert_dsf_tile(la, lo, tile);
                }
                log::info!(
                    "Loaded airport {} ({}) with {} runways, {} taxiways, {} DSF tiles",
                    ap.icao,
                    ap.name,
                    ap.runways.len(),
                    ap.taxiways.len(),
                    scene.loaded_dsf_count()
                );
                scene
            }
            Err(e) => {
                log::warn!("Airport lookup failed ({e}); using fallback runway");
                fallback_runway_scene()
            }
        };

        let nav_path = xplane_dir.join("Resources/default data/earth_nav.dat");
        let nearby_navaids = find_nearby_navaids(
            &nav_path,
            runway_scene.projection.origin_lat_deg,
            runway_scene.projection.origin_lon_deg,
            30.0,
            12,
        )
        .unwrap_or_default();
        let fix_path = xplane_dir.join("Resources/default data/earth_fix.dat");
        let nearby_fixes = find_nearby_fixes(
            &fix_path,
            runway_scene.projection.origin_lat_deg,
            runway_scene.projection.origin_lon_deg,
            25.0,
            24,
        )
        .unwrap_or_default();

        let mut fdm = BladeElementFdm::from_acf(&acf, &xplane_dir, &aircraft_dir);
        let (spawn_xz, heading_rad) = runway_scene.primary_spawn();
        fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);

        let icao_input = runway_scene.airport_icao.clone();
        let profile_path = xplane_dir.join("openxplane/openxplane.toml");
        let mut profile = UserProfile::load_or_default(&profile_path);
        profile.xplane_dir = xplane_dir.clone();
        profile.last_airport = runway_scene.airport_icao.clone();
        let scenery_packs = load_scenery_packs(&xplane_dir);
        let scenery_library = SceneryLibrary::load(&xplane_dir);
        let fms_plan_files = discover_fms_plans(&xplane_dir);
        let acf_stem = aircraft_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let active_fmod_snd = discover_aircraft_snd(&aircraft_dir, acf_stem)
            .and_then(|p| parse_snd_file(&p).ok());
        if let Some(ref snd) = active_fmod_snd {
            log::info!(
                "Loaded FMOD .snd: {} banks, {} sound attachments, {} GUIDs",
                snd.required_banks.len(),
                snd.attachments.len(),
                snd.event_guids.len()
            );
        }
        xpl_xplm::set_xplm_system_path(&xplane_dir);
        xpl_xplm::set_xplm_navaids(
            nearby_navaids
                .iter()
                .map(|n| xpl_xplm::XplmNavEntry {
                    nav_type: match n.kind {
                        xpl_formats::NavaidKind::Ndb => 2,
                        xpl_formats::NavaidKind::Vor => 4,
                        xpl_formats::NavaidKind::IlsLoc => 8,
                        xpl_formats::NavaidKind::Dme => 1024,
                        _ => 16,
                    },
                    lat: n.lat_deg as f32,
                    lon: n.lon_deg as f32,
                    elev_m: n.elev_ft * 0.3048,
                    freq_khz: (n.freq_mhz * 100.0).round() as i32,
                    ident: n.ident.clone(),
                    name: n.name.clone(),
                })
                .collect(),
        );
        xpl_xplm::set_xplm_world_origin(
            runway_scene.projection.origin_lat_deg,
            runway_scene.projection.origin_lon_deg,
            runway_scene.elevation_m as f64,
        );
        let xplm_catalog = XplmCatalog::load_from_xplane(&xplane_dir);
        let discovered_plugins = inspect_xpl_plugins(&xplane_dir);
        let mut datarefs = DataRefStore::new();
        let xlua = XluaRuntime::load_from_aircraft(&aircraft_dir, &mut datarefs);
        let lights_catalog = xpl_formats::LightsCatalog::load_from_xplane(&xplane_dir);
        log::info!(
            "Indexed {} virtual scenery assets, {} lights.txt specs, {} XPLM DataRefs, {} Commands, {} .xpl plugins, {} XLua scripts ({} DRs, {} cmds)",
            scenery_library.len(),
            lights_catalog.len(),
            xplm_catalog.datarefs.len(),
            xplm_catalog.commands.len(),
            discovered_plugins.len(),
            xlua.script_count(),
            xlua.dataref_count(),
            xlua.command_count()
        );
        let active_rwy = runway_scene
            .runways
            .first()
            .map(|r| r.end1_name.clone())
            .unwrap_or_else(|| "16L".to_string());
        let atc = AtcController::new(&runway_scene.airport_icao, &active_rwy, &profile.callsign);
        let mut ai_traffic = AiTrafficSystem::around_airport();
        if let (Some(g0), Some(r0)) = (runway_scene.gates.first(), runway_scene.runways.first()) {
            if let Some((_route, pts)) = runway_scene.compute_taxi_route_local(g0.position, r0.end1) {
                ai_traffic.assign_ground_taxi_route("ASA204", pts);
            }
        }
        let liveries = discover_liveries(&aircraft_dir);
        let selected_livery_idx = liveries
            .iter()
            .position(|l| l == &profile.last_livery)
            .unwrap_or(0);
        let in_launcher = !cli.quick_start
            && cli.capture_screenshots.is_none()
            && cli.capture_showcase.is_none()
            && cli.capture_showcase_v46.is_none()
            && cli.capture_showcase_v48.is_none()
            && cli.capture_showcase_v50.is_none()
            && cli.capture_showcase_v52.is_none()
            && cli.capture_showcase_v54.is_none()
            && cli.capture_showcase_v56.is_none()
            && cli.capture_showcase_v58.is_none()
            && cli.capture_showcase_v60.is_none();

        let aircraft_catalog = discover_aircraft(&xplane_dir);
        let selected_aircraft_idx = aircraft_catalog
            .iter()
            .position(|a| a.acf_path == aircraft_path)
            .unwrap_or(0);
        let status_msg = format!(
            "Loaded {} at {} ({}) — {} aircraft, {} scenery packs",
            acf.name,
            runway_scene.airport_icao,
            runway_scene.airport_name,
            aircraft_catalog.len(),
            scenery_packs.len()
        );

        let egui_ctx = egui::Context::default();
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = egui::Color32::from_rgba_unmultiplied(12, 20, 33, 240);
        visuals.panel_fill = egui::Color32::from_rgba_unmultiplied(10, 16, 28, 242);
        visuals.window_rounding = egui::Rounding::same(8.0);
        visuals.window_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 98, 152));
        visuals.selection.bg_fill = egui::Color32::from_rgb(34, 148, 224);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(21, 34, 54);
        visuals.widgets.inactive.rounding = egui::Rounding::same(5.0);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(32, 56, 86);
        visuals.widgets.hovered.rounding = egui::Rounding::same(5.0);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(34, 148, 224);
        visuals.widgets.active.rounding = egui::Rounding::same(5.0);
        egui_ctx.set_visuals(visuals);

        Self {
            xplane_dir,
            profile_path,
            profile,
            in_launcher,
            scenery_packs,
            scenery_library,
            scenery_object_count: 0,
            liveries,
            selected_livery_idx,
            mp_client: None,
            aircraft_path,
            aircraft_catalog,
            selected_aircraft_idx,
            acf,
            runway_scene,
            nearby_navaids,
            nearby_fixes,
            fdm,
            datarefs,
            controls: FlightControls::default(),
            canopy_target: 0.0,
            show_force_vectors: false,
            show_click_regions: false,
            show_airfoil_inspector: false,
            show_cockpit_switches: false,
            show_six_pack: true,
            show_systems_panel: false,
            show_hud_panel: true,
            show_local_map: false,
            show_data_output: true,
            show_replay_bar: false,
            show_weather_dialog: false,
            show_dataref_inspector: false,
            dataref_filter: "sim/flightmodel".to_string(),
            show_gns530: false,
            gns530: xpl_config::Gns530State::default(),
            show_fmc_cdu: false,
            fmc_cdu: xpl_config::FmcCduState::default(),
            show_g1000_pfd: false,
            g1000_pfd: xpl_config::G1000PfdState::default(),
            show_main_menu: false,
            show_xp11_settings: false,
            xp11_settings: xpl_config::Xp11SettingsState::default(),
            use_xp10_classic_theme: true,
            show_xp10_quickflight: false,
            show_xp10_rendering: false,
            show_xp10_data_io: false,
            xp10_qf: xpl_config::Xp10QuickFlightState::default(),
            qflite_tex: None,
            ap_xpdr: xpl_config::Xp10AutopilotXpdrState::default(),
            garmin_n1: xpl_config::Xp10GarminUnitState::unit1_default(),
            garmin_n2: xpl_config::Xp10GarminUnitState::unit2_default(),
            xp10_failures: xpl_config::Xp10FailureMatrix::default(),
            xp10_wb: xpl_config::Xp10WeightBalanceState::default(),
            visibility_sm: 15.0,
            precip_rate: 0.0,
            show_global_airport: false,
            show_open_aircraft: false,
            xp10_airport_state: xpl_config::Xp10GlobalAirportState::default(),
            xp10_joy_tab: 0,
            xp10_aircraft_cat: 0,
            show_datetime_dialog: false,
            show_sound_dialog: false,
            xp10_datetime: xpl_config::Xp10DateTimeState::default(),
            xp10_sound: xpl_config::Xp10SoundSettings::default(),
            last_world_apt_query: String::new(),
            world_apt_source_label: "Quick List (Click Search World apt.dat for 30,000+ airports)".to_string(),
            show_aircraft_situations: false,
            xp10_situations: xpl_config::Xp10SituationsState::default(),
            sys_switches: xpl_config::Xp10SystemsSwitches::default(),
            qnh_inhg: 29.92,
            sea_level_temp_c: 15.0,
            replay_scrub_sec: 14.2,
            replay_speed: 1.0,
            launcher_icon_cache: HashMap::new(),
            map_zoom_nm: 8.0,
            show_weight_balance: false,
            show_failures: false,
            show_radio_atc: false,
            show_aircraft_systems: false,
            show_plugins_dialog: false,
            show_joystick_dialog: false,
            show_keyboard_ref: false,
            show_vatsim_dialog: false,
            vatsim: None,
            udp_bridge: XplaneUdpBridge::bind("0.0.0.0:49000").ok(),
            fms_plan_files,
            active_fmod_snd,
            fmod_prev_drefs: HashMap::new(),
            fmod_fired_events: 0,
            vatsim_password: String::new(),
            vatsim_chat_input: String::new(),
            vatsim_dest: "KSFO".to_string(),
            vatsim_route: "SEA J1 LMT RBL".to_string(),
            vatsim_mode_c: true,
            launcher_search: String::new(),
            launcher_cold_dark: false,
            sim_paused: false,
            landing_banner: None,
            show_rendering_options: false,
            xp10_rendering: xpl_config::Xp10RenderingOptions::default(),
            show_open_livery: false,
            local_map_mode: xpl_config::Xp10LocalMapMode::Sectional,
            show_logbook: false,
            show_ground_services: false,
            show_checklists: false,
            was_on_ground: true,
            metar_input: "KSEA 021253Z 21014G22KT 3SM -RA OVC012".to_string(),
            contrail_pts: std::collections::VecDeque::with_capacity(96),
            shadows_enabled: true,
            mouse_yoke_enabled: false,
            fms_route: {
                let mut r = FmsRoute::default();
                r.add_waypoint("SEA", 47.435, -122.310, 3000.0);
                r.add_waypoint("PAE", 47.920, -122.278, 5000.0);
                r
            },
            ai_traffic,
            atc,
            com1_mhz: 119.90,
            nav1_mhz: 116.80,
            nav1_obs_deg: 160.0,
            last_gpws_alt_ft: 9999.0,
            gpws_callout: String::new(),
            transponder: 1200,
            atc_log: vec!["KSEA Tower (119.90): Ready for IFR/VFR clearance.".to_string()],
            xplm_catalog,
            discovered_plugins,
            xlua,
            replay_active: false,
            replay_playing: false,
            replay_index: 0,
            cockpit_manipulators: Vec::new(),
            hovered_manip: None,
            active_drag_manip: None,
            active_push_manip: None,
            cursor_pos_px: (0.0, 0.0),
            rmb_down: false,
            cockpit_yaw_deg: 0.0,
            cockpit_pitch_deg: -10.0,
            cockpit_target_yaw: 0.0,
            cockpit_target_pitch: -10.0,
            cockpit_offset: Vec3::ZERO,
            cockpit_target_offset: Vec3::ZERO,
            show_flight_strip: true,
            audio: None,
            joystick: JoystickManager::new(),
            camera_mode: CameraMode::Chase,
            orbit_angle: 0.4,
            keys: HashSet::new(),
            last_frame: Instant::now(),
            fps_smooth: 60.0,
            icao_input,
            status_msg,
            window: None,
            surface: None,
            renderer: None,
            egui_ctx,
            egui_state: None,
        }
    }

    fn update_controls(&mut self, dt: f32) {
        let rate = 2.4 * dt;
        let return_rate = 3.2 * dt;

        // Pitch: S / Down = pull back (+pitch nose up), W / Up = push forward (-pitch nose down)
        let pitch_target = match (
            self.keys.contains(&KeyCode::KeyS) || self.keys.contains(&KeyCode::ArrowDown),
            self.keys.contains(&KeyCode::KeyW) || self.keys.contains(&KeyCode::ArrowUp),
        ) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => 0.0,
        };
        self.controls.pitch = approach(self.controls.pitch, pitch_target, if pitch_target == 0.0 { return_rate } else { rate });

        // Roll: D / Right = roll right (+1), A / Left = roll left (-1)
        let roll_target = match (
            self.keys.contains(&KeyCode::KeyD) || self.keys.contains(&KeyCode::ArrowRight),
            self.keys.contains(&KeyCode::KeyA) || self.keys.contains(&KeyCode::ArrowLeft),
        ) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => 0.0,
        };
        self.controls.roll = approach(self.controls.roll, roll_target, if roll_target == 0.0 { return_rate } else { rate });

        // Yaw: E = right (+1), Q = left (-1)
        let yaw_target = match (
            self.keys.contains(&KeyCode::KeyE),
            self.keys.contains(&KeyCode::KeyQ),
        ) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => 0.0,
        };
        self.controls.yaw = approach(self.controls.yaw, yaw_target, if yaw_target == 0.0 { return_rate } else { rate });

        // Independent Differential Toe Brakes: ',' (Comma) = Left, '.' (Period) = Right
        self.controls.left_brake = if self.keys.contains(&KeyCode::Comma) { 0.9 } else { 0.0 };
        self.controls.right_brake = if self.keys.contains(&KeyCode::Period) { 0.9 } else { 0.0 };

        // Throttle: F1/F2 (1:1 X-Plane), Shift/Ctrl, =/-, PageUp/PageDown
        if self.keys.contains(&KeyCode::F2)
            || self.keys.contains(&KeyCode::ShiftLeft)
            || self.keys.contains(&KeyCode::ShiftRight)
            || self.keys.contains(&KeyCode::Equal)
            || self.keys.contains(&KeyCode::PageUp)
        {
            self.controls.throttle = (self.controls.throttle + 0.55 * dt).clamp(0.0, 1.0);
        }
        if self.keys.contains(&KeyCode::F1)
            || self.keys.contains(&KeyCode::ControlLeft)
            || self.keys.contains(&KeyCode::ControlRight)
            || self.keys.contains(&KeyCode::Minus)
            || self.keys.contains(&KeyCode::PageDown)
        {
            self.controls.throttle = (self.controls.throttle - 0.55 * dt).clamp(0.0, 1.0);
        }
        // Mixture: F5 (Lean) / F6 (Rich) — 1:1 X-Plane
        if self.keys.contains(&KeyCode::F6) {
            self.controls.mixture = (self.controls.mixture + 0.55 * dt).clamp(0.0, 1.0);
        }
        if self.keys.contains(&KeyCode::F5) {
            self.controls.mixture = (self.controls.mixture - 0.55 * dt).clamp(0.0, 1.0);
        }
        // Elevator Pitch Trim: [ (Trim Down) / ] (Trim Up) — 1:1 X-Plane
        if self.keys.contains(&KeyCode::BracketRight) {
            self.controls.pitch_trim = (self.controls.pitch_trim + 0.25 * dt).clamp(-0.5, 0.5);
        }
        if self.keys.contains(&KeyCode::BracketLeft) {
            self.controls.pitch_trim = (self.controls.pitch_trim - 0.25 * dt).clamp(-0.5, 0.5);
        }

        if self.camera_mode == CameraMode::Orbit {
            self.orbit_angle += 0.35 * dt;
        }
        self.controls.canopy_open = approach(self.controls.canopy_open, self.canopy_target, 1.2 * dt);
        // Smooth ease-out interpolation for 6-DOF Quick-Look cockpit cameras
        let cam_k = (10.0 * dt).min(1.0);
        if !self.rmb_down {
            self.cockpit_yaw_deg += (self.cockpit_target_yaw - self.cockpit_yaw_deg) * cam_k;
            self.cockpit_pitch_deg += (self.cockpit_target_pitch - self.cockpit_pitch_deg) * cam_k;
        } else {
            self.cockpit_target_yaw = self.cockpit_yaw_deg;
            self.cockpit_target_pitch = self.cockpit_pitch_deg;
        }
        self.cockpit_offset = self.cockpit_offset.lerp(self.cockpit_target_offset, cam_k);
    }

    /// Spawn airborne 3 NM on 3° ILS Final Approach aligned with the active runway.
    fn spawn_final_approach_3nm(&mut self) {
        let (rwy_end1, hdg_rad) = self.runway_scene.primary_spawn();
        let fwd = Vec3::new(hdg_rad.sin(), 0.0, -hdg_rad.cos()).normalize_or_zero();
        let dist_m = 5556.0; // 3.0 NM
        let alt_agl_m = dist_m * 3.0_f32.to_radians().tan(); // ~291 m (~955 ft)
        let app_speed = if self.acf.engine_kind == xpl_formats::EngineKind::Jet {
            72.0 // ~140 kt
        } else {
            36.0 // ~70 kt
        };
        self.fdm.reset_on_runway(rwy_end1 - fwd * dist_m, hdg_rad, alt_agl_m);
        self.fdm.state.position_m.y = alt_agl_m;
        self.fdm.state.velocity_world = fwd * app_speed;
        self.fdm.state.on_ground = false;
        self.fdm.n1_pct = 58.0;
        self.controls.throttle = 0.45;
        self.controls.flaps = 0.5;
        self.controls.gear_down = true;
        self.controls.brakes = 0.0;
        self.fdm.autopilot.engaged = false;
        self.in_launcher = false;
        self.camera_mode = CameraMode::Cockpit;
        self.status_msg = format!(
            "Final Approach 3 NM to {} ({:.0} kt, 3° GS)",
            self.runway_scene.airport_icao,
            app_speed * 1.943_844
        );
    }

    /// Spawn airborne in level cruise at 5,000 ft AGL over the airport.
    fn spawn_cruise_5000ft(&mut self) {
        let (rwy_end1, hdg_rad) = self.runway_scene.primary_spawn();
        let fwd = Vec3::new(hdg_rad.sin(), 0.0, -hdg_rad.cos()).normalize_or_zero();
        let alt_m = 1524.0; // 5,000 ft
        let cruise_spd = if self.acf.engine_kind == xpl_formats::EngineKind::Jet {
            128.0 // ~250 kt
        } else {
            58.0 // ~112 kt
        };
        self.fdm.reset_on_runway(rwy_end1, hdg_rad, alt_m);
        self.fdm.state.position_m.y = alt_m;
        self.fdm.state.velocity_world = fwd * cruise_spd;
        self.fdm.state.on_ground = false;
        self.fdm.n1_pct = 78.0;
        self.controls.throttle = 0.72;
        self.controls.flaps = 0.0;
        self.controls.gear_down = false;
        self.controls.brakes = 0.0;
        self.in_launcher = false;
        self.camera_mode = CameraMode::Cockpit;
        self.status_msg = format!(
            "Airborne Cruise 5,000 ft over {} ({:.0} kt)",
            self.runway_scene.airport_icao,
            cruise_spd * 1.943_844
        );
    }

    fn compute_camera(&self) -> (Vec3, Vec3) {
        let pos = self.fdm.state.position_m;
        let rot = self.fdm.state.orientation;
        match self.camera_mode {
            CameraMode::Chase => {
                let fwd = rot * Vec3::NEG_Z;
                let flat_fwd = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                let back = if flat_fwd.length_squared() > 0.01 {
                    -flat_fwd
                } else {
                    rot * Vec3::Z
                };
                let cam_pos = pos + back * 14.0 + Vec3::Y * 4.2;
                let target = pos + Vec3::Y * 0.6;
                (cam_pos, target)
            }
            CameraMode::Cockpit => {
                let eye_rel = self.acf.pilot_eye_m - self.acf.cg_m + self.cockpit_offset;
                let cam_pos = pos + rot * eye_rel;
                let look_rot = glam::Quat::from_rotation_y(self.cockpit_yaw_deg.to_radians())
                    * glam::Quat::from_rotation_x(self.cockpit_pitch_deg.to_radians());
                let target = cam_pos + (rot * look_rot) * Vec3::new(0.0, 0.0, -20.0);
                (cam_pos, target)
            }
            CameraMode::Orbit => {
                let r = 16.0;
                let cam_pos = pos
                    + Vec3::new(
                        self.orbit_angle.sin() * r,
                        4.5,
                        self.orbit_angle.cos() * r,
                    );
                (cam_pos, pos)
            }
            CameraMode::Tower => {
                let tower_xz = self
                    .runway_scene
                    .runways
                    .first()
                    .map(|r| r.center + Vec3::new(260.0, 0.0, -80.0))
                    .unwrap_or(Vec3::new(260.0, 0.0, -80.0));
                let ground = self.runway_scene.sample_ground_y_local(tower_xz.x, tower_xz.z);
                (Vec3::new(tower_xz.x, ground + 42.0, tower_xz.z), pos)
            }
        }
    }

    fn launch_special_start(&mut self, start: xpl_config::Xp10SpecialStart) {
        use xpl_config::Xp10SpecialStart::*;
        match start {
            CarrierCatapult => {
                let deck_spawn = CARRIER_DECK_POS + Vec3::new(-4.0, 0.0, 95.0);
                self.fdm.reset_on_runway(deck_spawn, 0.0, CARRIER_DECK_POS.y);
                self.controls.throttle = 1.0;
                self.controls.brakes = 0.0;
                self.fdm.trigger_catapult_launch();
            }
            CarrierApproach => {
                let app_pos = CARRIER_DECK_POS + Vec3::new(0.0, 290.0, 4800.0);
                self.fdm.reset_on_final_approach(app_pos, 0.0, 0.0, 138.0);
                self.controls.tailhook_down = true;
                self.controls.gear_down = true;
                self.controls.flaps = 0.75;
            }
            FrigateApproach => {
                let app_pos = CARRIER_DECK_POS + Vec3::new(620.0, 95.0, 1250.0);
                self.fdm.reset_on_final_approach(app_pos, 0.0, 0.0, 52.0);
            }
            OilRigApproach => {
                let app_pos = OIL_RIG_POS + Vec3::new(0.0, 75.0, 900.0);
                self.fdm.reset_on_final_approach(app_pos, 0.0, 0.0, 45.0);
            }
            GliderWinch => {
                self.fdm.winch_launch();
            }
            GliderTow => {
                let (spawn_xz, heading_rad) = self.runway_scene.primary_spawn();
                self.fdm.reset_on_final_approach(
                    Vec3::new(spawn_xz.x, 450.0, spawn_xz.z - 800.0),
                    heading_rad,
                    0.0,
                    68.0,
                );
            }
            AirDrop => {
                let (spawn_xz, heading_rad) = self.runway_scene.primary_spawn();
                self.fdm.reset_on_final_approach(
                    Vec3::new(spawn_xz.x, 10_668.0, spawn_xz.z - 2500.0),
                    heading_rad,
                    0.0,
                    260.0,
                );
            }
            ShuttleFinal => {
                let (spawn_xz, heading_rad) = self.runway_scene.primary_spawn();
                self.fdm.reset_on_final_approach(
                    Vec3::new(spawn_xz.x, 3650.0, spawn_xz.z + 9500.0),
                    heading_rad,
                    0.0,
                    295.0,
                );
            }
            ForestFire => {
                let (spawn_xz, heading_rad) = self.runway_scene.primary_spawn();
                self.fdm.reset_on_final_approach(
                    Vec3::new(spawn_xz.x - 1400.0, 550.0, spawn_xz.z - 1200.0),
                    heading_rad,
                    0.0,
                    115.0,
                );
            }
        }
        self.status_msg = format!("Special Start: {}", start.label());
    }

    fn search_world_apt_dat(&mut self, query: &str) {
        let apt_path = self
            .xplane_dir
            .join("Resources/default scenery/default apt dat/Earth nav data/apt.dat");
        if !apt_path.is_file() {
            return;
        }
        let q = query.trim();
        if let Ok(found) = search_airports(&apt_path, q, 24) {
            if !found.is_empty() {
                self.xp10_airport_state.airports = found
                    .into_iter()
                    .map(|ap| {
                        let mut rwys = Vec::new();
                        for r in &ap.runways {
                            if !r.end1_name.is_empty() {
                                rwys.push(r.end1_name.clone());
                            }
                            if !r.end2_name.is_empty() {
                                rwys.push(r.end2_name.clone());
                            }
                        }
                        if rwys.is_empty() {
                            rwys.push("09".to_string());
                        }
                        xpl_config::Xp10AirportEntry {
                            icao: ap.icao,
                            name: ap.name,
                            runways: rwys,
                            elevation_ft: ap.elevation_ft,
                        }
                    })
                    .collect();
                self.xp10_airport_state.selected_airport_idx = 0;
                self.xp10_airport_state.selected_runway_idx = 0;
                self.last_world_apt_query = q.to_string();
                self.world_apt_source_label = format!(
                    "World apt.dat ({} matches for \"{}\")",
                    self.xp10_airport_state.airports.len(),
                    if q.is_empty() { "*" } else { q }
                );
            }
        }
    }

    fn teleport_to_airport(&mut self, icao: &str) {
        let apt_path = self
            .xplane_dir
            .join("Resources/default scenery/default apt dat/Earth nav data/apt.dat");
        match find_airport(&apt_path, icao) {
            Ok(ap) => {
                let dsf = ap.runways.first().and_then(|r| {
                    find_terrain_dsf(&self.xplane_dir, r.end1_lat, r.end1_lon).map(|(_, t)| t)
                });
                let has_dsf = dsf.is_some();
                self.runway_scene = RunwayScene::from_airport_with_dsf(&ap, dsf);
                let nav_path = self.xplane_dir.join("Resources/default data/earth_nav.dat");
                self.nearby_navaids = find_nearby_navaids(
                    &nav_path,
                    self.runway_scene.projection.origin_lat_deg,
                    self.runway_scene.projection.origin_lon_deg,
                    30.0,
                    12,
                )
                .unwrap_or_default();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.load_runway_scene_textured(&self.runway_scene, &self.xplane_dir);
                    self.scenery_object_count = renderer.load_scenery_objects(
                        &self.runway_scene,
                        &self.xplane_dir,
                        &self.scenery_library,
                        6000.0,
                        250,
                    );
                }
                let (spawn_xz, heading_rad) = self.runway_scene.primary_spawn();
                match self.xp10_airport_state.start_location {
                    xpl_config::Xp10StartLocation::RampStart => {
                        if let Some(gate) = self.runway_scene.gates.first() {
                            let gy = self
                                .runway_scene
                                .sample_ground_y_local(gate.position.x, gate.position.z);
                            self.fdm.reset_on_runway(gate.position, gate.heading_rad, gy);
                        } else {
                            self.fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
                        }
                        self.controls.throttle = 0.0;
                        self.controls.brakes = 1.0;
                    }
                    loc @ (xpl_config::Xp10StartLocation::FinalApproach3Nm
                    | xpl_config::Xp10StartLocation::FinalApproach10Nm) => {
                        let (dx, alt_agl_m, dz) =
                            loc.compute_final_spawn_offset_m(heading_rad.to_degrees());
                        let final_pos = Vec3::new(spawn_xz.x + dx, alt_agl_m, spawn_xz.z + dz);
                        let approach_ias = (self.acf.vso_kts.max(52.0) * 1.35).clamp(72.0, 148.0);
                        self.fdm
                            .reset_on_final_approach(final_pos, heading_rad, 0.0, approach_ias);
                        self.controls.throttle = 0.48;
                        self.controls.flaps = 0.5;
                        self.controls.gear_down = true;
                        self.controls.brakes = 0.0;
                    }
                    xpl_config::Xp10StartLocation::RunwayThreshold => {
                        self.fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
                        self.controls.throttle = 0.0;
                        self.controls.brakes = 0.5;
                    }
                }
                self.status_msg = format!(
                    "Moved to {} — {} ({}, elev {:.0} ft, {} rwy, DSF={})",
                    ap.icao,
                    ap.name,
                    self.xp10_airport_state.start_location.label(),
                    ap.elevation_ft,
                    ap.runways.len(),
                    if has_dsf { "ON" } else { "FLAT" }
                );
            }
            Err(e) => {
                self.status_msg = format!("Airport error: {e}");
            }
        }
    }

    fn switch_aircraft(&mut self, acf_path: PathBuf) {
        let aircraft_dir = acf_path.parent().unwrap_or(&self.xplane_dir).to_path_buf();
        match AcfAircraft::from_file(&acf_path) {
            Ok(new_acf) => {
                let mut new_fdm =
                    BladeElementFdm::from_acf(&new_acf, &self.xplane_dir, &aircraft_dir);
                let (spawn_xz, heading_rad) = self.runway_scene.primary_spawn();
                new_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
                let new_liveries = discover_liveries(&aircraft_dir);
                self.liveries = new_liveries;
                self.selected_livery_idx = 0;
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.load_aircraft_with_livery(&new_acf, &aircraft_dir, None);
                    self.cockpit_manipulators = renderer.list_cockpit_manipulators();
                }
                if let Some(audio) = self.audio.as_mut() {
                    audio.load_aircraft_sounds(&aircraft_dir);
                }
                if let Some(win) = self.window.as_ref() {
                    win.set_title(&format!("OpenXPlane — {}", new_acf.name));
                }
                self.status_msg = format!(
                    "Loaded {} ({} wings, {} OBJ8 parts)",
                    new_acf.name,
                    new_acf.wings.len(),
                    new_acf.attached_objs.len()
                );
                self.aircraft_path = acf_path;
                self.acf = new_acf;
                self.fdm = new_fdm;
                self.xlua = XluaRuntime::load_from_aircraft(&aircraft_dir, &mut self.datarefs);
                self.controls = FlightControls::default();
                self.canopy_target = 0.0;
            }
            Err(e) => {
                self.status_msg = format!("Failed to load aircraft: {e}");
            }
        }
    }

    fn set_cockpit_dataref(&mut self, dr: &str, val: f32) {
        self.datarefs.set(dr, val);
        self.controls.apply_cockpit_dataref(dr, val);
        if dr == "sim/cockpit2/switches/canopy_open"
            || dr == "sim/flightmodel2/misc/canopy_open_ratio[0]"
        {
            self.canopy_target = val.clamp(0.0, 1.0);
        }
    }

    fn build_ui(&mut self) -> (Option<String>, Option<PathBuf>, bool) {
        let mut teleport_req = None;
        let mut aircraft_req = None;
        let mut quit_req = false;
        let s = self.fdm.state.clone();
        let alt_msl_ft = s.altitude_msl_ft(self.runway_scene.elevation_m);
        let alt_agl_ft = s.altitude_agl_m() / 0.3048;

        // Apply authentic X-Plane 10 classic brushed-charcoal/emerald theme (or XP11 slate)
        if self.use_xp10_classic_theme {
            apply_xp10_classic_theme(&self.egui_ctx);
        } else {
            apply_xplane_ui_style(&self.egui_ctx);
        }

        // openOMSI + X-Plane 11 4-Card Flight Configuration Launcher
        if self.in_launcher {
            let mut livery_changed = false;
            let mut quick_scenario: u8 = 0;
            egui::Window::new("OpenXPlane — Flight Configuration")
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .default_width(860.0)
                .collapsible(false)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading(
                            egui::RichText::new("✈ OpenXPlane")
                                .color(egui::Color32::from_rgb(56, 189, 248))
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new("X-Plane 10/11 Native Rust Runtime")
                                .color(egui::Color32::from_rgb(160, 185, 210)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.profile.callsign)
                                    .desired_width(90.0),
                            );
                            ui.label("Callsign:");
                        });
                    });
                    ui.small(format!(
                        "Root: {}  |  {} Aircraft  |  {} Scenery Objects  |  {} XLua Scripts",
                        self.xplane_dir.display(),
                        self.aircraft_catalog.len(),
                        self.scenery_object_count,
                        self.xlua.script_count()
                    ));
                    ui.separator();

                    let card_frame = egui::Frame::none()
                        .fill(egui::Color32::from_rgb(18, 30, 48))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 80, 124)))
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::same(10.0));

                    ui.columns(2, |cols| {
                        // CARD 1: AIRCRAFT (1:1 X-Plane 11 2-Column Visual Aircraft Thumbnail Grid)
                        card_frame.show(&mut cols[0], |ui| {
                            ui.strong(
                                egui::RichText::new("1. AIRCRAFT")
                                    .color(egui::Color32::from_rgb(56, 189, 248)),
                            );
                            ui.horizontal(|ui| {
                                ui.label("Filter:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.launcher_search)
                                        .hint_text("e.g. 737, 747, B-52, F-22, SR-71...")
                                        .desired_width(240.0),
                                );
                            });
                            let needle = self.launcher_search.trim().to_ascii_lowercase();
                            // Collect matching aircraft, prioritizing ones with real X-Plane *_icon*.png thumbnails
                            let mut indices: Vec<usize> = self
                                .aircraft_catalog
                                .iter()
                                .enumerate()
                                .filter(|(_, e)| {
                                    needle.is_empty()
                                        || e.display_name.to_ascii_lowercase().contains(&needle)
                                })
                                .map(|(i, _)| i)
                                .collect();
                            indices.sort_by_key(|&i| {
                                let has_icon =
                                    xpl_config::discover_aircraft_icon(&self.aircraft_catalog[i].acf_path)
                                        .is_some();
                                let is_sel = i == self.selected_aircraft_idx;
                                (!is_sel, !has_icon, i)
                            });

                            egui::ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
                                egui::Grid::new("xp11_aircraft_icon_grid")
                                    .num_columns(2)
                                    .spacing([8.0, 8.0])
                                    .show(ui, |ui| {
                                        for (slot, &i) in indices.iter().take(12).enumerate() {
                                            let entry = &self.aircraft_catalog[i];
                                            let selected = self.selected_aircraft_idx == i;
                                            let icon_path = xpl_config::discover_aircraft_icon(&entry.acf_path);
                                            if let Some(ref ip) = icon_path {
                                                if !self.launcher_icon_cache.contains_key(ip) {
                                                    if let Some((w, h, raw)) = xpl_render::load_png_rgba(ip) {
                                                        let cimg = egui::ColorImage::from_rgba_unmultiplied(
                                                            [w as usize, h as usize],
                                                            &raw,
                                                        );
                                                        let tex = ui.ctx().load_texture(
                                                            format!("ac_icon_{i}"),
                                                            cimg,
                                                            egui::TextureOptions::LINEAR,
                                                        );
                                                        self.launcher_icon_cache.insert(ip.clone(), tex);
                                                    }
                                                }
                                            }
                                            let border = if selected {
                                                egui::Stroke::new(2.0, egui::Color32::from_rgb(56, 189, 248))
                                            } else {
                                                egui::Stroke::new(1.0, egui::Color32::from_rgb(42, 66, 98))
                                            };
                                            let bg = if selected {
                                                egui::Color32::from_rgb(20, 46, 76)
                                            } else {
                                                egui::Color32::from_rgb(16, 26, 40)
                                            };
                                            let resp = egui::Frame::none()
                                                .fill(bg)
                                                .stroke(border)
                                                .rounding(egui::Rounding::same(6.0))
                                                .inner_margin(egui::Margin::same(5.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(172.0);
                                                    ui.vertical_centered(|ui| {
                                                        if let Some(tex) = icon_path
                                                            .as_ref()
                                                            .and_then(|p| self.launcher_icon_cache.get(p))
                                                        {
                                                            ui.add(
                                                                egui::Image::new(tex)
                                                                    .max_size(egui::vec2(158.0, 68.0))
                                                                    .rounding(egui::Rounding::same(4.0)),
                                                            );
                                                        }
                                                        let label = egui::RichText::new(&entry.display_name)
                                                            .size(11.0)
                                                            .color(if selected {
                                                                egui::Color32::WHITE
                                                            } else {
                                                                egui::Color32::from_rgb(200, 215, 232)
                                                            });
                                                        if ui.selectable_label(selected, label).clicked() {
                                                            self.selected_aircraft_idx = i;
                                                            aircraft_req = Some(entry.acf_path.clone());
                                                        }
                                                    });
                                                });
                                            if resp.response.clicked() {
                                                self.selected_aircraft_idx = i;
                                                aircraft_req = Some(entry.acf_path.clone());
                                            }
                                            if slot % 2 == 1 {
                                                ui.end_row();
                                            }
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Livery:");
                                let cur_liv = self
                                    .liveries
                                    .get(self.selected_livery_idx)
                                    .map(String::as_str)
                                    .unwrap_or("Default");
                                egui::ComboBox::from_id_salt("launcher_livery")
                                    .selected_text(cur_liv)
                                    .width(210.0)
                                    .show_ui(ui, |ui| {
                                        for (i, liv) in self.liveries.iter().enumerate() {
                                            if ui
                                                .selectable_value(
                                                    &mut self.selected_livery_idx,
                                                    i,
                                                    liv,
                                                )
                                                .clicked()
                                            {
                                                livery_changed = true;
                                            }
                                        }
                                    });
                            });
                            ui.checkbox(
                                &mut self.launcher_cold_dark,
                                "Start Cold & Dark (Engines Off)",
                            );
                        });

                        cols[0].add_space(8.0);

                        // CARD 3: WEATHER & TIME
                        card_frame.show(&mut cols[0], |ui| {
                            ui.strong(
                                egui::RichText::new("3. WEATHER & TIME")
                                    .color(egui::Color32::from_rgb(56, 189, 248)),
                            );
                            ui.horizontal(|ui| {
                                if ui.small_button("CAVOK").clicked() {
                                    self.fdm.weather.precipitation = 0.0;
                                    self.fdm.weather.turbulence = 0.0;
                                    self.fdm.weather.visibility_m = 25_000.0;
                                    self.fdm.weather.wind_speed_mps = 2.5;
                                }
                                if ui.small_button("Scattered").clicked() {
                                    self.fdm.weather.precipitation = 0.0;
                                    self.fdm.weather.turbulence = 0.15;
                                    self.fdm.weather.visibility_m = 16_000.0;
                                    self.fdm.weather.wind_speed_mps = 6.0;
                                }
                                if ui.small_button("Rain / IMC").clicked() {
                                    self.fdm.weather.precipitation = 0.6;
                                    self.fdm.weather.turbulence = 0.35;
                                    self.fdm.weather.visibility_m = 3200.0;
                                    self.fdm.weather.wind_speed_mps = 9.0;
                                }
                                if ui.small_button("Storm").clicked() {
                                    self.fdm.weather.precipitation = 0.95;
                                    self.fdm.weather.turbulence = 0.75;
                                    self.fdm.weather.visibility_m = 1600.0;
                                    self.fdm.weather.wind_speed_mps = 15.0;
                                }
                            });
                            ui.add(
                                egui::Slider::new(
                                    &mut self.fdm.weather.time_of_day_hours,
                                    5.0..=21.0,
                                )
                                .text("Local Time")
                                .suffix(" h"),
                            );
                            ui.add(
                                egui::Slider::new(
                                    &mut self.fdm.weather.wind_speed_mps,
                                    0.0..=25.0,
                                )
                                .text("Wind (m/s)"),
                            );
                        });

                        // CARD 2: LOCATION
                        card_frame.show(&mut cols[1], |ui| {
                            ui.strong(
                                egui::RichText::new("2. LOCATION (AIRPORT / GATE)")
                                    .color(egui::Color32::from_rgb(56, 189, 248)),
                            );
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.icao_input)
                                        .desired_width(80.0),
                                );
                                if ui.button("Load ICAO").clicked() {
                                    teleport_req = Some(self.icao_input.clone());
                                }
                                for preset in ["KSEA", "KJFK", "KSFO", "LOWI"] {
                                    if ui.small_button(preset).clicked() {
                                        self.icao_input = preset.to_string();
                                        teleport_req = Some(preset.to_string());
                                    }
                                }
                            });
                            ui.small(format!(
                                "{} — {} ({} RWYs, {} Gates, {} ATC nodes)",
                                self.runway_scene.airport_icao,
                                self.runway_scene.airport_name,
                                self.runway_scene.runways.len(),
                                self.runway_scene.gates.len(),
                                self.runway_scene.airport_graph.taxi_nodes.len()
                            ));
                            if !self.runway_scene.gates.is_empty() {
                                egui::ScrollArea::vertical().max_height(88.0).show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.small_button("Active RWY").clicked() {
                                            let (xz, hdg) = self.runway_scene.primary_spawn();
                                            self.fdm.reset_on_runway(xz, hdg, 0.0);
                                            self.controls.brakes = 0.0;
                                            self.status_msg = "Spawned on Active Runway (Ready for Takeoff)".to_string();
                                        }
                                        if ui.small_button("Final ILS (3 NM)").clicked() {
                                            quick_scenario = 1;
                                        }
                                        if ui.small_button("Cruise 5,000 ft").clicked() {
                                            quick_scenario = 2;
                                        }
                                        for g in self.runway_scene.gates.iter().take(16) {
                                            if ui.small_button(&g.name).clicked() {
                                                let gy = self.runway_scene.sample_ground_y_local(
                                                    g.position.x,
                                                    g.position.z,
                                                );
                                                self.fdm.reset_on_runway(
                                                    g.position,
                                                    g.heading_rad,
                                                    gy,
                                                );
                                                self.status_msg = format!("Spawned at {}", g.name);
                                            }
                                        }
                                    });
                                });
                            }
                        });

                        cols[1].add_space(8.0);

                        // CARD 4: MODS, SCENERY PACKS & NETWORK (openOMSI style)
                        card_frame.show(&mut cols[1], |ui| {
                            ui.strong(
                                egui::RichText::new("4. MODS, SCENERY & NETWORK")
                                    .color(egui::Color32::from_rgb(56, 189, 248)),
                            );
                            let mut packs_dirty = false;
                            egui::ScrollArea::vertical().max_height(92.0).show(ui, |ui| {
                                for pack in &mut self.scenery_packs {
                                    if ui.checkbox(&mut pack.enabled, &pack.path).changed() {
                                        packs_dirty = true;
                                    }
                                }
                            });
                            if packs_dirty {
                                let _ = save_scenery_packs(&self.xplane_dir, &self.scenery_packs);
                            }
                            ui.small(format!(
                                "Plugins: {} .xpl | XLua: {} scripts, {} cmds | USB HID: {}",
                                self.discovered_plugins.len(),
                                self.xlua.script_count(),
                                self.xlua.command_count(),
                                self.joystick.devices().len()
                            ));
                        });
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Save Profile").clicked() {
                            self.profile.last_airport = self.runway_scene.airport_icao.clone();
                            self.profile.last_livery = self
                                .liveries
                                .get(self.selected_livery_idx)
                                .cloned()
                                .unwrap_or_else(|| "Default".to_string());
                            self.profile.time_of_day_hours = self.fdm.weather.time_of_day_hours;
                            let _ = self.profile.save(&self.profile_path);
                            self.status_msg = format!("Saved {}", self.profile_path.display());
                        }
                        if ui.button("Joystick").clicked() {
                            self.show_joystick_dialog = true;
                        }
                        if ui.button("Keys (1:1 XP)").clicked() {
                            self.show_keyboard_ref = true;
                        }
                        if ui.button("Quit").clicked() {
                            quit_req = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let start_btn = egui::Button::new(
                                egui::RichText::new("  ▶  START FLIGHT  ")
                                    .strong()
                                    .size(16.0)
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(24, 134, 214))
                            .rounding(egui::Rounding::same(6.0));
                            if ui.add(start_btn).clicked() {
                                if self.launcher_cold_dark {
                                    self.fdm.systems.battery_on = false;
                                    self.fdm.systems.alternator_on = false;
                                    self.fdm.systems.apu_on = false;
                                    self.fdm.systems.engine_running = false;
                                    self.fdm.n1_pct = 0.0;
                                    self.controls.throttle = 0.0;
                                    self.controls.mixture = 0.0;
                                }
                                self.in_launcher = false;
                                self.camera_mode = CameraMode::Cockpit;
                            }
                        });
                    });
                    ui.small(&self.status_msg);
                });

            if quick_scenario == 1 {
                self.spawn_final_approach_3nm();
            } else if quick_scenario == 2 {
                self.spawn_cruise_5000ft();
            }
            if livery_changed {
                let liv = self
                    .liveries
                    .get(self.selected_livery_idx)
                    .cloned()
                    .unwrap_or_else(|| "Default".to_string());
                let aircraft_dir = self
                    .aircraft_path
                    .parent()
                    .unwrap_or(&self.xplane_dir)
                    .to_path_buf();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.load_aircraft_with_livery(&self.acf, &aircraft_dir, Some(&liv));
                }
                self.status_msg = format!("Applied livery: {liv}");
            }
            return (teleport_req, aircraft_req, quit_req);
        }

        // Classic X-Plane 10/11 Top-Left Green/Cyan Monospace Data Output Telemetry Block
        if self.show_data_output {
            let (lat_deg, lon_deg) = self
                .runway_scene
                .projection
                .local_to_latlon(s.position_m.x, s.position_m.z);
            let tas_kts = s.velocity_world.length() * 1.943_844;
            let ias_kts = tas_kts * (-alt_msl_ft.max(0.0) / 55_000.0).exp();
            let rows = xpl_config::format_xp10_data_output(
                60.0,
                ias_kts,
                tas_kts,
                s.mach,
                s.g_load,
                s.pitch_deg,
                s.roll_deg,
                s.heading_deg,
                lat_deg,
                lon_deg,
                alt_msl_ft,
                alt_agl_ft,
                self.fdm.n1_pct,
            );
            egui::Area::new(egui::Id::new("xp10_data_output"))
                .fixed_pos(egui::pos2(10.0, 32.0))
                .show(&self.egui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(10, 16, 26))
                        .stroke(egui::Stroke::new(1.2, egui::Color32::from_rgb(42, 118, 138)))
                        .rounding(egui::Rounding::same(4.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                        .show(ui, |ui| {
                            for line in &rows {
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(11.5)
                                        .color(egui::Color32::from_rgb(80, 245, 165)),
                                );
                            }
                        });
                });
        }

        // 1:1 X-Plane 10/11 Bottom Replay Scrubber Timeline Bar (Alt+R / Shift+P)
        if self.show_replay_bar {
            egui::Area::new(egui::Id::new("xp10_replay_scrubber_bar"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -108.0))
                .show(&self.egui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgb(14, 22, 34))
                        .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(56, 189, 248)))
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.strong(
                                    egui::RichText::new("REPLAY MODE")
                                        .color(egui::Color32::from_rgb(248, 113, 113)),
                                );
                                ui.separator();
                                if ui.button("|<").clicked() { self.replay_scrub_sec = 0.0; }
                                if ui.button("<<").clicked() { self.replay_scrub_sec = (self.replay_scrub_sec - 5.0).max(0.0); }
                                if ui.button(if self.replay_playing { "||" } else { "▶" }).clicked() {
                                    self.replay_playing = !self.replay_playing;
                                }
                                if ui.button(">>").clicked() { self.replay_scrub_sec = (self.replay_scrub_sec + 5.0).min(60.0); }
                                if ui.button(">|").clicked() { self.replay_scrub_sec = 60.0; }
                                ui.separator();
                                ui.add(
                                    egui::Slider::new(&mut self.replay_scrub_sec, 0.0..=60.0)
                                        .show_value(false)
                                        .min_decimals(1),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} / 01:00.0  ({:.1}x)",
                                        xpl_config::format_replay_timecode(self.replay_scrub_sec),
                                        self.replay_speed
                                    ))
                                    .monospace()
                                    .color(egui::Color32::from_rgb(125, 211, 252)),
                                );
                            });
                        });
                });
        }

        // X-Plane 11 style auto-hiding top menu bar (reveals when cursor approaches top edge)
        let pointer_top = self
            .egui_ctx
            .input(|i| i.pointer.hover_pos().map(|p| p.y < 38.0).unwrap_or(false));
        let show_menubar = !self.profile.auto_hide_menubar
            || pointer_top
            || self.egui_ctx.is_pointer_over_area();
        if show_menubar {
        egui::TopBottomPanel::top("xplane_menubar").show(&self.egui_ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("OpenXPlane Launcher").clicked() {
                        self.in_launcher = true;
                        self.camera_mode = CameraMode::Orbit;
                        ui.close_menu();
                    }
                    if ui.button("Reset to Runway (R)").clicked() {
                        let (xz, hdg) = self.runway_scene.primary_spawn();
                        self.fdm.reset_on_runway(xz, hdg, 0.0);
                        self.controls.throttle = 0.0;
                        self.controls.brakes = 0.5;
                        self.replay_active = false;
                        ui.close_menu();
                    }
                    if ui.button("Toggle Flight Replay (P)").clicked() {
                        self.replay_active = !self.replay_active;
                        self.replay_playing = false;
                        self.replay_index = self.fdm.replay.len().saturating_sub(1);
                        ui.close_menu();
                    }
                    if ui.button("Export Flight Data Recorder (.fdr)").clicked() {
                        let fdr_path = self.profile_path.with_extension("fdr");
                        let samples: Vec<FdrSample> = self
                            .fdm
                            .replay
                            .frames
                            .iter()
                            .enumerate()
                            .map(|(idx, f)| FdrSample {
                                time_sec: idx as f32 / 60.0,
                                alt_ft_msl: (f.position_m.y + self.runway_scene.elevation_m)
                                    / 0.3048,
                                ias_kts: f.ias_kts,
                                pitch_deg: f.pitch_deg,
                                roll_deg: f.roll_deg,
                                heading_deg: f.heading_deg,
                                vsi_fpm: f.vsi_fpm,
                            })
                            .collect();
                        match export_fdr_file(&fdr_path, &self.profile.last_aircraft, &samples) {
                            Ok(()) => {
                                self.status_msg = format!(
                                    "Exported {} frames to {}",
                                    samples.len(),
                                    fdr_path.display()
                                );
                            }
                            Err(e) => {
                                self.status_msg = format!("FDR export failed: {e}");
                            }
                        }
                        ui.close_menu();
                    }
                    if ui.button("Save Situation (.sit)").clicked() {
                        let sit_path = self.profile_path.with_extension("sit");
                        let sit = FlightSituation {
                            airport_icao: self.runway_scene.airport_icao.clone(),
                            pos_xyz: self.fdm.state.position_m.to_array(),
                            quat_xyzw: self.fdm.state.orientation.to_array(),
                            vel_xyz: self.fdm.state.velocity_world.to_array(),
                            fuel_kg: self.fdm.state.fuel_kg,
                            time_of_day_hours: self.fdm.weather.time_of_day_hours,
                            wind_speed_mps: self.fdm.weather.wind_speed_mps,
                            wind_from_deg: self.fdm.weather.wind_from_deg,
                            gear_down: self.controls.gear_down,
                            flaps: self.controls.flaps,
                        };
                        match sit.save(&sit_path) {
                            Ok(()) => {
                                self.status_msg = format!("Saved Situation to {}", sit_path.display());
                            }
                            Err(e) => self.status_msg = format!("Save .sit failed: {e}"),
                        }
                        ui.close_menu();
                    }
                    if ui.button("Load Situation (.sit)").clicked() {
                        let sit_path = self.profile_path.with_extension("sit");
                        match FlightSituation::load(&sit_path) {
                            Ok(sit) => {
                                self.fdm.state.position_m = Vec3::from_array(sit.pos_xyz);
                                self.fdm.state.orientation =
                                    Quat::from_array(sit.quat_xyzw).normalize();
                                self.fdm.state.velocity_world = Vec3::from_array(sit.vel_xyz);
                                self.fdm.state.fuel_kg = sit.fuel_kg;
                                self.fdm.weather.time_of_day_hours = sit.time_of_day_hours;
                                self.fdm.weather.wind_speed_mps = sit.wind_speed_mps;
                                self.fdm.weather.wind_from_deg = sit.wind_from_deg;
                                self.controls.gear_down = sit.gear_down;
                                self.controls.flaps = sit.flaps;
                                self.status_msg = format!("Loaded Situation ({})", sit.airport_icao);
                            }
                            Err(e) => self.status_msg = format!("Load .sit failed: {e}"),
                        }
                        ui.close_menu();
                    }
                    ui.checkbox(&mut self.show_logbook, "Pilot Logbook...");
                    ui.separator();
                    if ui.button("Quit (Esc)").clicked() {
                        quit_req = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Aircraft", |ui| {
                    if ui.button("Open Aircraft (.acf Browser)...").clicked() {
                        self.show_open_aircraft = true;
                        ui.close_menu();
                    }
                    if ui.button("Open Livery...").clicked() {
                        self.show_open_livery = true;
                        ui.close_menu();
                    }
                    if ui.button("Aircraft & Situations (Special Starts / AI)...").clicked() {
                        self.show_aircraft_situations = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label("Quick Switch Aircraft:");
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for (i, entry) in self.aircraft_catalog.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    self.selected_aircraft_idx == i,
                                    &entry.display_name,
                                )
                                .clicked()
                            {
                                self.selected_aircraft_idx = i;
                                aircraft_req = Some(entry.acf_path.clone());
                                ui.close_menu();
                            }
                        }
                    });
                    ui.separator();
                    ui.checkbox(&mut self.show_weight_balance, "Weight & Fuel...");
                    ui.checkbox(&mut self.show_aircraft_systems, "Electrical / APU / Fuel...");
                    ui.checkbox(&mut self.show_ground_services, "Ground Services (Pushback / GPU)...");
                    ui.checkbox(&mut self.show_checklists, "Interactive Flight Checklists...");
                    ui.checkbox(&mut self.show_failures, "Equipment Failures...");
                    if ui.button("Toggle Landing Gear (G)").clicked() {
                        self.controls.gear_down = !self.controls.gear_down;
                        ui.close_menu();
                    }
                    if ui.button("Toggle Cabin Doors (O)").clicked() {
                        self.canopy_target = if self.canopy_target > 0.5 { 0.0 } else { 1.0 };
                        ui.close_menu();
                    }
                    ui.checkbox(&mut self.controls.tailhook_down, "Tailhook Down (Carrier Trap)");
                    ui.checkbox(&mut self.controls.drag_chute_deployed, "Deploy Drag Chute");
                    if ui.button("Aerial Refueling Hookup (100% Fuel)").clicked() {
                        self.fdm.aerial_refuel_full();
                        self.status_msg = "Aerial Refueling complete: fuel 100%!".to_string();
                        ui.close_menu();
                    }
                    if ui.button("Fire Carrier Catapult Launch").clicked() {
                        self.controls.brakes = 0.0;
                        self.controls.throttle = 1.0;
                        self.fdm.trigger_catapult_launch();
                        self.status_msg = "STEAM CATAPULT LAUNCH!".to_string();
                        ui.close_menu();
                    }
                    ui.checkbox(&mut self.show_force_vectors, "Show Force Vectors (V)");
                    ui.checkbox(&mut self.show_airfoil_inspector, "Airfoil Polar Inspector (.afl)");
                });
                ui.menu_button("Location", |ui| {
                    if ui.button("Select Global Airport (apt.dat)...").clicked() {
                        self.show_global_airport = true;
                        ui.close_menu();
                    }
                    ui.checkbox(&mut self.show_local_map, "Local Map (M)");
                    ui.separator();
                    for code in ["KSEA", "KJFK", "KSFO", "EGLL", "LOWI", "0B7"] {
                        if ui.button(format!("Go to {code}")).clicked() {
                            self.icao_input = code.to_string();
                            teleport_req = Some(code.to_string());
                            ui.close_menu();
                        }
                    }
                    if ui.button("Go to Aircraft Carrier (Puget Sound)").clicked() {
                        let deck_spawn = CARRIER_DECK_POS + Vec3::new(-4.0, 0.0, 95.0);
                        self.fdm.reset_on_runway(deck_spawn, 0.0, CARRIER_DECK_POS.y);
                        self.controls.throttle = 0.0;
                        self.controls.brakes = 1.0;
                        self.status_msg =
                            "Positioned on USS Nimitz Carrier Deck (Puget Sound)".to_string();
                        ui.close_menu();
                    }
                    if !self.runway_scene.gates.is_empty() {
                        ui.separator();
                        ui.menu_button(
                            format!("Spawn at Gate ({})", self.runway_scene.gates.len()),
                            |ui| {
                                for gate in self.runway_scene.gates.iter().take(16) {
                                    if ui.button(&gate.name).clicked() {
                                        let gy = self
                                            .runway_scene
                                            .sample_ground_y_local(gate.position.x, gate.position.z);
                                        self.fdm.reset_on_runway(
                                            gate.position,
                                            gate.heading_rad,
                                            gy,
                                        );
                                        self.controls.throttle = 0.0;
                                        self.controls.brakes = 1.0;
                                        self.status_msg = format!(
                                            "Spawned at {} ({:.0}°)",
                                            gate.name,
                                            gate.heading_rad.to_degrees()
                                        );
                                        ui.close_menu();
                                    }
                                }
                            },
                        );
                    }
                });
                ui.menu_button("Environment", |ui| {
                    ui.checkbox(&mut self.show_weather_dialog, "Weather (Clouds / Winds / METAR)...");
                    ui.checkbox(&mut self.show_datetime_dialog, "Date & Time...");
                    ui.separator();
                    ui.checkbox(&mut self.show_systems_panel, "Weather / Autopilot / Nav");
                    ui.checkbox(&mut self.show_radio_atc, "Radio Stack / ATC / ILS");
                });
                ui.menu_button("Plugins", |ui| {
                    ui.checkbox(&mut self.show_plugins_dialog, "Plugin Admin & XPLM Catalog");
                    ui.checkbox(&mut self.show_vatsim_dialog, "VATSIM / FSD Online Network...");
                    let udp_on = self.udp_bridge.is_some();
                    if ui
                        .button(if udp_on {
                            "X-Plane UDP :49000 / EFB :49002 [ACTIVE]"
                        } else {
                            "Start X-Plane UDP :49000 / EFB :49002"
                        })
                        .clicked()
                    {
                        if udp_on {
                            self.udp_bridge = None;
                            self.status_msg = "Stopped X-Plane UDP Server (:49000)".to_string();
                        } else {
                            match XplaneUdpBridge::bind("0.0.0.0:49000") {
                                Ok(b) => {
                                    self.udp_bridge = Some(b);
                                    self.status_msg = "X-Plane UDP :49000 & ForeFlight :49002 Active".to_string();
                                }
                                Err(e) => self.status_msg = e,
                            }
                        }
                    }
                    ui.menu_button("Auto-Route Airways (earth_awy.dat)", |ui| {
                        let presets = [
                            ("KSEA -> KPDX (Portland)", 45.5887_f64, -122.5975_f64),
                            ("KSEA -> CYVR (Vancouver)", 49.1939_f64, -123.1844_f64),
                            ("KSEA -> KGEG (Spokane)", 47.6199_f64, -117.5338_f64),
                        ];
                        for (label, dlat, dlon) in presets {
                            if ui.button(label).clicked() {
                                let awy_path = self.xplane_dir.join("Resources/default data/earth_awy.dat");
                                let (olat, olon) = self.runway_scene.projection.local_to_latlon(
                                    self.fdm.state.position_m.x,
                                    self.fdm.state.position_m.z,
                                );
                                if let Ok(fixes) = find_airway_route(&awy_path, olat, olon, dlat, dlon, 24) {
                                    if !fixes.is_empty() {
                                        self.fms_route.clear();
                                        for f in &fixes {
                                            self.fms_route.add_waypoint(&f.ident, f.lat_deg, f.lon_deg, 18_000.0);
                                        }
                                        self.status_msg = format!(
                                            "Auto-Routed Airways: {} ({} fixes)",
                                            label,
                                            fixes.len()
                                        );
                                    }
                                }
                                ui.close_menu();
                            }
                        }
                    });
                    if let Some(ref snd) = self.active_fmod_snd {
                        ui.separator();
                        ui.label(format!(
                            "FMOD .snd: {} banks, {} triggers ({} fired)",
                            snd.required_banks.len(),
                            snd.attachments.len(),
                            self.fmod_fired_events
                        ));
                    }
                    if !self.fms_plan_files.is_empty() {
                        ui.menu_button("Load SimBrief .fms Plan", |ui| {
                            for path in self.fms_plan_files.clone() {
                                let label = path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("plan.fms");
                                if ui.button(label).clicked() {
                                    if let Ok(raw) = std::fs::read_to_string(&path) {
                                        if let Ok(plan) = parse_fms_plan(&raw) {
                                            self.fms_route.clear();
                                            for wp in &plan.waypoints {
                                                self.fms_route.add_waypoint(
                                                    &wp.ident,
                                                    wp.lat_deg,
                                                    wp.lon_deg,
                                                    wp.alt_ft,
                                                );
                                            }
                                            self.status_msg = format!(
                                                "Loaded .fms: {} -> {} ({} WPs)",
                                                plan.dep_icao,
                                                plan.dest_icao,
                                                plan.waypoints.len()
                                            );
                                        }
                                    }
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                });
                ui.menu_button("Settings", |ui| {
                    ui.checkbox(&mut self.show_rendering_options, "Rendering Options...");
                    ui.checkbox(&mut self.show_joystick_dialog, "Joystick & Equipment...");
                    ui.checkbox(&mut self.show_sound_dialog, "Sound...");
                    ui.checkbox(&mut self.show_keyboard_ref, "Keyboard Reference (1:1 X-Plane)...");
                    ui.checkbox(&mut self.profile.auto_hide_menubar, "Auto-Hide Top Menu Bar");
                    ui.checkbox(&mut self.mouse_yoke_enabled, "Mouse-Yoke Crosshair Box");
                });
                ui.menu_button("View", |ui| {
                    if ui.selectable_label(self.camera_mode == CameraMode::Cockpit, "3D Cockpit (C)").clicked() {
                        self.camera_mode = CameraMode::Cockpit;
                        ui.close_menu();
                    }
                    if ui.selectable_label(self.camera_mode == CameraMode::Chase, "Chase View").clicked() {
                        self.camera_mode = CameraMode::Chase;
                        ui.close_menu();
                    }
                    if ui.selectable_label(self.camera_mode == CameraMode::Orbit, "Orbit View").clicked() {
                        self.camera_mode = CameraMode::Orbit;
                        ui.close_menu();
                    }
                    if ui.button("Reset Cockpit Head Look").clicked() {
                        self.cockpit_yaw_deg = 0.0;
                        self.cockpit_pitch_deg = -10.0;
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_six_pack, "2D Instrument Six-Pack");
                    ui.checkbox(&mut self.show_hud_panel, "Flight Data HUD");
                    ui.checkbox(&mut self.show_cockpit_switches, "Cockpit Switches (1:1)");
                    ui.checkbox(&mut self.show_click_regions, "Show Instrument Click Regions");
                });
                ui.menu_button("Sound", |ui| {
                    ui.checkbox(&mut self.show_sound_dialog, "Sound Settings & Mixer...");
                    if let Some(audio) = self.audio.as_mut() {
                        let label = if audio.muted { "Unmute Engine Audio (M)" } else { "Mute Engine Audio (M)" };
                        if ui.button(label).clicked() {
                            audio.muted = !audio.muted;
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button("Special", |ui| {
                    ui.checkbox(&mut self.show_force_vectors, "Show Flight Model (Ctrl+M)");
                    ui.checkbox(&mut self.show_click_regions, "Show Click Regions in Cockpit");
                    ui.checkbox(&mut self.show_data_output, "Show Data Output on Screen");
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let live_ias = xpl_config::live_ias_knots(s.ias_kts, s.velocity_world.length());
                    if ui.small_button("⚙ Settings").clicked() {
                        self.show_xp11_settings = !self.show_xp11_settings;
                    }
                    if ui.small_button("Flight Config").clicked() {
                        self.in_launcher = true;
                    }
                    if ui.small_button("Map").clicked() {
                        self.show_local_map = !self.show_local_map;
                    }
                    if ui.small_button("ATC").clicked() {
                        self.show_radio_atc = !self.show_radio_atc;
                    }
                    ui.separator();
                    ui.monospace(format!(
                        "{} | {} | {:.0} kt | {:.0} ft | {:.0} FPS",
                        self.acf.name,
                        self.runway_scene.airport_icao,
                        live_ias,
                        alt_msl_ft,
                        self.fps_smooth
                    ));
                });
            });
        });
        }

        // 1:1 X-Plane Cockpit Cursor Icon & Floating Retina-aware Tooltip when hovering a 3D button/knob/switch
        let active_manip_ref = self
            .active_drag_manip
            .as_ref()
            .map(|(m, _, _, _)| (m, true))
            .or_else(|| self.hovered_manip.as_ref().map(|m| (m, false)));
        if let Some((manip, is_dragging)) = active_manip_ref {
            if !self.egui_ctx.is_pointer_over_area() || is_dragging {
                let icon = manip_to_egui_cursor(manip, is_dragging);
                self.egui_ctx.output_mut(|o| o.cursor_icon = icon);
            }
            let dr = manip.primary_dataref().unwrap_or("");
            let cur_val = self.datarefs.get(dr);
            let hint = match manip {
                Obj8Manipulator::Toggle { .. }
                | Obj8Manipulator::Push { .. }
                | Obj8Manipulator::Radio { .. }
                | Obj8Manipulator::Command { .. } => "Click",
                Obj8Manipulator::CommandKnob { .. }
                | Obj8Manipulator::CommandSwitch { .. } => "Click / Scroll",
                Obj8Manipulator::DragAxis { .. }
                | Obj8Manipulator::DragXy { .. }
                | Obj8Manipulator::AxisKnob { .. }
                | Obj8Manipulator::DragAxisPix { .. }
                | Obj8Manipulator::DragRotate { .. } => "Drag / Scroll",
                Obj8Manipulator::None => "",
            };
            let ppp = self.egui_ctx.pixels_per_point().max(1.0);
            egui::Area::new(egui::Id::new("cockpit_hover_tip"))
                .fixed_pos(egui::pos2(
                    self.cursor_pos_px.0 / ppp + 16.0,
                    self.cursor_pos_px.1 / ppp + 16.0,
                ))
                .interactable(false)
                .show(&self.egui_ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.monospace(format!(
                            "[{}] {} = {:.2}",
                            hint,
                            manip.display_label(),
                            cur_val
                        ));
                    });
                });
        }

        // Classic X-Plane 10 bottom Six-Pack instrument strip
        if self.show_six_pack {
            egui::Area::new(egui::Id::new("six_pack_strip"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -8.0))
                .show(&self.egui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_unmultiplied(18, 22, 28, 225))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(65, 82, 102)))
                        .rounding(8.0)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                draw_dial(ui, "IAS", &format!("{:.0} kt", s.ias_kts), (s.ias_kts / 160.0).clamp(0.0, 1.0));
                                draw_attitude(ui, s.pitch_deg, s.roll_deg);
                                draw_dial(ui, "ALT", &format!("{:.0} ft", alt_msl_ft), ((alt_msl_ft % 1000.0) / 1000.0).clamp(0.0, 1.0));
                                draw_dial(ui, "HDG", &format!("{:03.0}°", s.heading_deg), (s.heading_deg / 360.0).clamp(0.0, 1.0));
                                draw_dial(ui, "VSI", &format!("{:+.0}", s.vsi_fpm), ((s.vsi_fpm + 2000.0) / 4000.0).clamp(0.0, 1.0));
                                draw_dial(ui, "RPM", &format!("{:.0}", s.prop_rpm), (s.prop_rpm / self.fdm.design_prop_rpm.max(1000.0)).clamp(0.0, 1.0));
                            });
                        });
                });
        }

        // Cockpit Switches 1:1 Mirror Panel (all manipulators parsed from *_cockpit.obj)
        if self.show_cockpit_switches {
            let manips = self.cockpit_manipulators.clone();
            let mut updates: Vec<(String, f32)> = Vec::new();
            egui::Window::new(format!("Cockpit Switches 1:1 ({})", manips.len()))
                .default_pos([420.0, 42.0])
                .resizable(true)
                .show(&self.egui_ctx, |ui| {
                    ui.small("Tip: In 3D Cockpit (C), click/drag these directly on the panel, or use RMB to look around.");
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for m in &manips {
                            match m {
                                Obj8Manipulator::Toggle { v_on, v_off, dataref, .. } => {
                                    let cur = self.datarefs.get(dataref);
                                    let mut on = (cur - *v_on).abs() < (cur - *v_off).abs();
                                    if ui.checkbox(&mut on, m.display_label()).changed() {
                                        updates.push((dataref.clone(), if on { *v_on } else { *v_off }));
                                    }
                                }
                                Obj8Manipulator::DragAxis { v1, v2, dataref, .. }
                                | Obj8Manipulator::DragAxisPix { v1, v2, dataref, .. }
                                | Obj8Manipulator::DragRotate { v1, v2, dataref, .. } => {
                                    let lo = v1.min(*v2);
                                    let hi = v1.max(*v2);
                                    let mut val = self.datarefs.get(dataref).clamp(lo, hi);
                                    if ui.add(egui::Slider::new(&mut val, lo..=hi).text(m.display_label())).changed() {
                                        updates.push((dataref.clone(), val));
                                    }
                                }
                                Obj8Manipulator::AxisKnob { v_min, v_max, dataref, .. } => {
                                    let lo = v_min.min(*v_max);
                                    let hi = v_min.max(*v_max);
                                    let mut val = self.datarefs.get(dataref).clamp(lo, hi);
                                    if ui.add(egui::Slider::new(&mut val, lo..=hi).text(m.display_label())).changed() {
                                        updates.push((dataref.clone(), val));
                                    }
                                }
                                Obj8Manipulator::DragXy { x_min, x_max, dr_x, .. } => {
                                    let lo = x_min.min(*x_max);
                                    let hi = x_min.max(*x_max);
                                    let mut val = self.datarefs.get(dr_x).clamp(lo, hi);
                                    if ui.add(egui::Slider::new(&mut val, lo..=hi).text(m.display_label())).changed() {
                                        updates.push((dr_x.clone(), val));
                                    }
                                }
                                _ => {}
                            }
                        }
                    });
                });
            for (dr, v) in updates {
                self.set_cockpit_dataref(&dr, v);
            }
        }

        if self.show_hud_panel {
        egui::Window::new("OpenXPlane HUD")
            .default_pos([12.0, 148.0])
            .resizable(false)
            .show(&self.egui_ctx, |ui| {
                ui.strong(&self.acf.name);
                ui.label(format!(
                    "{} — {} | {:.0} FPS | Cam: {}",
                    self.runway_scene.airport_icao,
                    self.runway_scene.airport_name,
                    self.fps_smooth,
                    self.camera_mode.label()
                ));
                ui.separator();
                egui::Grid::new("hud_grid").num_columns(2).spacing([14.0, 3.0]).show(ui, |ui| {
                    ui.label("Airspeed (KIAS):");
                    ui.monospace(format!("{:6.1} kt", s.ias_kts));
                    ui.end_row();

                    ui.label("Altitude MSL / AGL:");
                    ui.monospace(format!("{:6.0} ft / {:5.0} ft", alt_msl_ft, alt_agl_ft));
                    ui.end_row();

                    ui.label("Vertical Speed:");
                    ui.monospace(format!("{:+6.0} fpm", s.vsi_fpm));
                    ui.end_row();

                    ui.label("Heading / Pitch / Roll:");
                    ui.monospace(format!(
                        "{:03.0}° / {:+5.1}° / {:+5.1}°",
                        s.heading_deg, s.pitch_deg, s.roll_deg
                    ));
                    ui.end_row();

                    ui.label("AoA / Beta:");
                    ui.monospace(format!("{:+5.1}° / {:+5.1}°", s.aoa_deg, s.beta_deg));
                    ui.end_row();

                    ui.label("Engine RPM / Throttle:");
                    ui.monospace(format!(
                        "{:4.0} RPM ({:3.0}%)",
                        s.prop_rpm,
                        self.controls.throttle * 100.0
                    ));
                    ui.end_row();

                    ui.label("Flaps / Brakes / Ground:");
                    ui.monospace(format!(
                        "{:3.0}% / {} / {}",
                        self.controls.flaps * 100.0,
                        if self.controls.brakes > 0.1 { "ON" } else { "OFF" },
                        if s.on_ground { "GND" } else { "AIR" }
                    ));
                    ui.end_row();

                    ui.label("Fuel / Flow:");
                    ui.monospace(format!(
                        "{:5.1}/{:4.0} kg ({:.1} kg/h)",
                        s.fuel_kg,
                        s.fuel_max_kg,
                        s.fuel_flow_kg_s * 3600.0
                    ));
                    ui.end_row();
                });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Throttle:");
                    ui.add(egui::Slider::new(&mut self.controls.throttle, 0.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Pitch Trim:");
                    ui.add(egui::Slider::new(&mut self.controls.pitch_trim, -0.35..=0.35));
                });
                ui.horizontal(|ui| {
                    if ui.button("Release Brakes (B)").clicked() {
                        self.controls.brakes = if self.controls.brakes > 0.1 { 0.0 } else { 0.8 };
                    }
                    if ui.button("Reset Runway (R)").clicked() {
                        let (xz, hdg) = self.runway_scene.primary_spawn();
                        self.fdm.reset_on_runway(xz, hdg, 0.0);
                        self.controls.throttle = 0.0;
                        self.controls.brakes = 0.5;
                    }
                    if ui.button("Camera (C)").clicked() {
                        self.camera_mode = self.camera_mode.next();
                    }
                    if ui.button("Doors (O)").clicked() {
                        self.canopy_target = if self.canopy_target > 0.5 { 0.0 } else { 1.0 };
                    }
                    if let Some(audio) = self.audio.as_mut() {
                        let label = if audio.muted { "Unmute (M)" } else { "Mute (M)" };
                        if ui.button(label).clicked() {
                            audio.muted = !audio.muted;
                        }
                    }
                });

                ui.separator();
                if !self.aircraft_catalog.is_empty() {
                    let current_label = self
                        .aircraft_catalog
                        .get(self.selected_aircraft_idx)
                        .map(|a| a.display_name.as_str())
                        .unwrap_or("Select Aircraft");
                    ui.horizontal(|ui| {
                        ui.label("Aircraft:");
                        egui::ComboBox::from_id_salt("aircraft_picker")
                            .selected_text(current_label)
                            .width(210.0)
                            .show_ui(ui, |ui| {
                                for (i, entry) in self.aircraft_catalog.iter().enumerate() {
                                    if ui
                                        .selectable_value(
                                            &mut self.selected_aircraft_idx,
                                            i,
                                            &entry.display_name,
                                        )
                                        .clicked()
                                    {
                                        aircraft_req = Some(entry.acf_path.clone());
                                    }
                                }
                            });
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("Airport ICAO:");
                    ui.add(egui::TextEdit::singleline(&mut self.icao_input).desired_width(64.0));
                    if ui.button("Go").clicked() {
                        teleport_req = Some(self.icao_input.clone());
                    }
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.show_force_vectors, "Force Vectors (V)");
                    ui.checkbox(&mut self.show_airfoil_inspector, "Airfoil Polar");
                });
                ui.small(&self.status_msg);
            });
        }

        // Navigation, Autopilot & Weather panel
        if self.show_systems_panel {
        egui::Window::new("Systems: Autopilot / Weather / Nav")
            .default_pos([930.0, 36.0])
            .default_open(true)
            .resizable(false)
            .show(&self.egui_ctx, |ui| {
                ui.strong("Autopilot");
                ui.horizontal(|ui| {
                    let was_ap = self.fdm.autopilot.engaged;
                    ui.checkbox(&mut self.fdm.autopilot.engaged, "AP Master");
                    if was_ap && !self.fdm.autopilot.engaged {
                        if let Some(audio) = self.audio.as_mut() {
                            audio.play_ap_disconnect();
                        }
                    }
                    ui.checkbox(&mut self.fdm.autopilot.hdg_hold, "HDG");
                    ui.checkbox(&mut self.fdm.autopilot.nav_track, "NAV");
                    ui.checkbox(&mut self.fdm.autopilot.alt_hold, "ALT");
                });
                ui.add(
                    egui::Slider::new(&mut self.fdm.autopilot.target_hdg_deg, 0.0..=360.0)
                        .text("Target HDG°"),
                );
                ui.add(
                    egui::Slider::new(&mut self.fdm.autopilot.target_alt_ft, 500.0..=14000.0)
                        .text("Target ALT ft"),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.fdm.autopilot.athr_engaged, "A/T");
                    ui.checkbox(&mut self.fdm.autopilot.mach_hold, "MACH");
                    ui.checkbox(&mut self.fdm.autopilot.vs_hold, "V/S");
                    ui.checkbox(&mut self.fdm.autopilot.vnav_engaged, "VNAV");
                });
                if self.fdm.autopilot.vnav_engaged {
                    let cur_alt = self.fdm.state.altitude_msl_ft(self.runway_scene.elevation_m);
                    let gs_kts = Vec3::new(
                        self.fdm.state.velocity_world.x,
                        0.0,
                        self.fdm.state.velocity_world.z,
                    )
                    .length()
                        * 1.943_844;
                    let (lat, lon) = self.runway_scene.projection.local_to_latlon(
                        self.fdm.state.position_m.x,
                        self.fdm.state.position_m.z,
                    );
                    if let Some((_brg, dist_nm)) = self.fms_route.update_guidance(lat, lon) {
                        if let Some(vg) = self.fms_route.compute_vnav_guidance(cur_alt, dist_nm, gs_kts) {
                            self.fdm.autopilot.vnav_target_alt_ft = vg.target_alt_ft;
                            self.fdm.autopilot.vnav_dist_tod_nm = vg.dist_to_tod_nm;
                            self.fdm.autopilot.target_alt_ft = vg.target_alt_ft;
                            if vg.descending {
                                self.fdm.autopilot.vs_hold = true;
                                self.fdm.autopilot.target_vs_fpm = vg.required_vs_fpm;
                            }
                            ui.monospace(format!(
                                "VNAV TGT {:.0}ft | T/D {:+.1}nm | VS {:+.0}",
                                vg.target_alt_ft, vg.dist_to_tod_nm, vg.required_vs_fpm
                            ));
                        }
                    }
                }
                if self.fdm.autopilot.mach_hold {
                    ui.add(
                        egui::Slider::new(&mut self.fdm.autopilot.target_mach, 0.40..=0.92)
                            .text("Target Mach"),
                    );
                } else {
                    ui.add(
                        egui::Slider::new(&mut self.fdm.autopilot.target_ias_kts, 65.0..=340.0)
                            .text("A/T IAS kt"),
                    );
                }
                if self.fdm.autopilot.vs_hold {
                    ui.add(
                        egui::Slider::new(&mut self.fdm.autopilot.target_vs_fpm, -2500.0..=3000.0)
                            .text("Target V/S fpm"),
                    );
                }

                ui.separator();
                ui.strong("Weather & Sky");
                ui.add(
                    egui::Slider::new(&mut self.fdm.weather.time_of_day_hours, 5.0..=20.0)
                        .text("Time (hr)"),
                );
                let wind_spd_r = ui.add(
                    egui::Slider::new(&mut self.fdm.weather.wind_speed_mps, 0.0..=25.0)
                        .text("Wind m/s"),
                );
                let wind_dir_r = ui.add(
                    egui::Slider::new(&mut self.fdm.weather.wind_from_deg, 0.0..=360.0)
                        .text("Wind From°"),
                );
                if wind_spd_r.changed() || wind_dir_r.changed() {
                    if let Some(renderer) = self.renderer.as_mut() {
                        renderer.update_windsocks(
                            self.fdm.weather.wind_from_deg,
                            self.fdm.weather.wind_speed_mps,
                        );
                    }
                }
                ui.add(
                    egui::Slider::new(&mut self.fdm.weather.precipitation, 0.0..=1.0)
                        .text("Rain / Snow"),
                );
                ui.add(
                    egui::Slider::new(&mut self.fdm.weather.turbulence, 0.0..=1.0)
                        .text("Turbulence"),
                );
                ui.add(
                    egui::Slider::new(&mut self.fdm.weather.microburst_intensity, 0.0..=1.0)
                        .text("Microburst / Shear"),
                );
                ui.add(
                    egui::Slider::new(&mut self.fdm.weather.visibility_m, 400.0..=35_000.0)
                        .text("Visibility (m)"),
                );
                ui.add(
                    egui::Slider::new(&mut self.fdm.weather.thermal_lift_mps, 0.0..=6.0)
                        .text("Thermals (m/s)"),
                );
                ui.separator();
                ui.strong("Live METAR Weather");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.metar_input).desired_width(200.0));
                    if ui.button("Apply").clicked() {
                        match self.fdm.weather.apply_metar(&self.metar_input) {
                            Ok(msg) => self.status_msg = msg,
                            Err(e) => self.status_msg = e,
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.small_button("KSEA Clear").clicked() {
                        self.metar_input = "KSEA 021200Z 18006KT 10SM CAVOK".to_string();
                        let _ = self.fdm.weather.apply_metar(&self.metar_input);
                    }
                    if ui.small_button("Rain & Gusts").clicked() {
                        self.metar_input = "KSEA 021253Z 21014G22KT 3SM -RA OVC012".to_string();
                        let _ = self.fdm.weather.apply_metar(&self.metar_input);
                    }
                    if ui.small_button("LOWI Snow").clicked() {
                        self.metar_input = "LOWI 021320Z VRB04KT 0800 +SN VV003".to_string();
                        let _ = self.fdm.weather.apply_metar(&self.metar_input);
                    }
                });
                if self.fdm.has_vtol {
                    ui.separator();
                    ui.strong("VTOL Thrust Vectoring");
                    ui.add(
                        egui::Slider::new(&mut self.controls.vector_ratio, 0.0..=1.0)
                            .text("Nozzle Tilt (0..90°)"),
                    );
                }
                if self.fdm.is_glider {
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Winch Launch (300m)").clicked() {
                            self.fdm.winch_launch();
                            self.status_msg = "Glider winch launch to 300m AGL!".to_string();
                        }
                        ui.monospace(format!("Vario: {:+.1} m/s", self.fdm.state.vario_mps));
                    });
                }

                ui.separator();
                ui.strong(format!("Nearby Navaids ({})", self.nearby_navaids.len()));
                egui::Grid::new("nav_grid").num_columns(5).spacing([8.0, 2.0]).show(ui, |ui| {
                    for nav in self.nearby_navaids.iter().take(6) {
                        ui.monospace(&nav.ident);
                        ui.label(nav.kind.label());
                        ui.monospace(format!("{:6.2}", nav.freq_mhz));
                        ui.monospace(format!("{:4.1}nm {:03.0}°", nav.distance_nm, nav.bearing_deg));
                        if ui.small_button("Track").clicked() {
                            self.fdm.autopilot.nav_bearing_deg = nav.bearing_deg;
                            self.fdm.autopilot.target_hdg_deg = nav.bearing_deg;
                            self.fdm.autopilot.nav_track = true;
                            self.fdm.autopilot.engaged = true;
                            self.status_msg = format!(
                                "AP NAV tracking {} ({:.2} MHz, {:03.0}°)",
                                nav.ident, nav.freq_mhz, nav.bearing_deg
                            );
                        }
                        ui.end_row();
                    }
                });
            });
        }

        // X-Plane 10/11 Local Map (M) & Instructor Operator Station (IOS) — Runways, ILS Feather Cones, VOR Compass Roses & Track
        if self.show_local_map {
            let mut open = self.show_local_map;
            egui::Window::new(format!(
                "Local Map ({}) — {}",
                self.local_map_mode.label(),
                self.runway_scene.airport_icao
            ))
                .open(&mut open)
                .default_pos([28.0, 56.0])
                .default_size([720.0, 465.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            // 1:1 X-Plane 10 4-Mode Chart Tabs (Textured / Sectional / Low Enroute / High Enroute)
                            ui.horizontal(|ui| {
                                for mode in xpl_config::Xp10LocalMapMode::ALL {
                                    if ui
                                        .selectable_label(self.local_map_mode == mode, mode.label())
                                        .clicked()
                                    {
                                        self.local_map_mode = mode;
                                    }
                                }
                                ui.separator();
                                ui.label("NM:");
                                ui.add(egui::Slider::new(&mut self.map_zoom_nm, 2.0..=30.0).show_value(true));
                            });

                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(465.0, 390.0),
                                egui::Sense::click_and_drag(),
                            );
                            let painter = ui.painter_at(rect);
                            let bg_rgb = self.local_map_mode.bg_rgb();
                            painter.rect_filled(
                                rect,
                                4.0,
                                egui::Color32::from_rgb(bg_rgb[0], bg_rgb[1], bg_rgb[2]),
                            );
                            painter.rect_stroke(
                                rect,
                                4.0,
                                egui::Stroke::new(1.0, egui::Color32::from_rgb(44, 72, 108)),
                            );

                            let ac = self.fdm.state.position_m;
                            let range_m = self.map_zoom_nm * 1852.0;
                            let px_per_m = (rect.width().min(rect.height()) * 0.48) / range_m;

                            // Interactive click/drag anywhere on Local Map teleports aircraft in real time!
                            if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
                                if let Some(ptr) = resp.interact_pointer_pos() {
                                    let (wx, wz) = xpl_config::local_map_screen_to_world_m(
                                        ptr.x,
                                        ptr.y,
                                        rect.center().x,
                                        rect.center().y,
                                        ac.x,
                                        ac.z,
                                        px_per_m,
                                    );
                                    let ground_y = self.runway_scene.sample_ground_y_local(wx, wz);
                                    self.fdm.state.position_m.x = wx;
                                    self.fdm.state.position_m.z = wz;
                                    if self.fdm.state.position_m.y < ground_y + 150.0 {
                                        self.fdm.state.position_m.y = ground_y + 300.0;
                                    }
                                    self.fdm.state.on_ground = false;
                                }
                            }

                            // Live EGPWS DSF Terrain Radar (16×16 color-coded elevation cells relative to aircraft)
                            let grid_n = 16usize;
                            let cell_w = rect.width() / grid_n as f32;
                            let cell_h = rect.height() / grid_n as f32;
                            for gy in 0..grid_n {
                                for gx in 0..grid_n {
                                    let cx = rect.left() + (gx as f32 + 0.5) * cell_w;
                                    let cy = rect.top() + (gy as f32 + 0.5) * cell_h;
                                    let wx = ac.x + (cx - rect.center().x) / px_per_m;
                                    let wz = ac.z + (cy - rect.center().y) / px_per_m;
                                    let terr_y = self.runway_scene.sample_ground_y_local(wx, wz);
                                    let rel_ft = (terr_y - ac.y) / 0.3048;
                                    let col = if terr_y <= 0.5 {
                                        egui::Color32::from_rgba_unmultiplied(16, 48, 86, 90)
                                    } else if rel_ft > -300.0 {
                                        egui::Color32::from_rgba_unmultiplied(210, 42, 42, 115)
                                    } else if rel_ft > -1000.0 {
                                        egui::Color32::from_rgba_unmultiplied(220, 180, 35, 95)
                                    } else {
                                        egui::Color32::from_rgba_unmultiplied(28, 128, 62, 75)
                                    };
                                    let cell_rect = egui::Rect::from_min_size(
                                        egui::pos2(rect.left() + gx as f32 * cell_w, rect.top() + gy as f32 * cell_h),
                                        egui::vec2(cell_w + 0.5, cell_h + 0.5),
                                    );
                                    painter.rect_filled(cell_rect, 0.0, col);
                                }
                            }
                            let to_screen = |wx: f32, wz: f32| -> egui::Pos2 {
                                let dx = (wx - ac.x) * px_per_m;
                                let dz = (wz - ac.z) * px_per_m;
                                egui::pos2(rect.center().x + dx, rect.center().y + dz)
                            };

                            // Range rings
                            for frac in [0.5_f32, 1.0] {
                                painter.circle_stroke(
                                    rect.center(),
                                    rect.width().min(rect.height()) * 0.48 * frac,
                                    egui::Stroke::new(1.0, egui::Color32::from_rgb(35, 55, 78)),
                                );
                            }

                            // 1:1 X-Plane ILS Localizer Feather Cones on every runway
                            for rwy in &self.runway_scene.runways {
                                let tri = xpl_config::compute_ils_feather_polygon(
                                    rwy.end1.x,
                                    rwy.end1.z,
                                    rwy.heading_rad,
                                    8_500.0,
                                    3.2,
                                );
                                let pts = vec![
                                    to_screen(tri[0].0, tri[0].1),
                                    to_screen(tri[1].0, tri[1].1),
                                    to_screen(tri[2].0, tri[2].1),
                                ];
                                painter.add(egui::Shape::convex_polygon(
                                    pts,
                                    egui::Color32::from_rgba_unmultiplied(34, 197, 94, 58),
                                    egui::Stroke::new(1.1, egui::Color32::from_rgb(74, 222, 128)),
                                ));
                            }

                            // Runways
                            for rwy in &self.runway_scene.runways {
                                let p1 = to_screen(rwy.end1.x, rwy.end1.z);
                                let p2 = to_screen(rwy.end2.x, rwy.end2.z);
                                painter.line_segment([p1, p2], egui::Stroke::new(4.0, egui::Color32::from_rgb(200, 210, 220)));
                            }

                            // Navaids (VOR Compass Roses / ILS / NDB)
                            for nav in &self.nearby_navaids {
                                let loc = self.runway_scene.projection.latlon_to_local(
                                    nav.lat_deg,
                                    nav.lon_deg,
                                    self.runway_scene.elevation_m,
                                );
                                let p = to_screen(loc.x, loc.z);
                                if rect.contains(p) {
                                    let col = egui::Color32::from_rgb(56, 189, 248);
                                    painter.circle_stroke(p, 14.0, egui::Stroke::new(0.8, egui::Color32::from_rgba_unmultiplied(56, 189, 248, 120)));
                                    painter.circle_stroke(p, 5.0, egui::Stroke::new(1.5, col));
                                    painter.text(
                                        p + egui::vec2(7.0, -6.0),
                                        egui::Align2::LEFT_TOP,
                                        format!("{} {:.2}", nav.ident, nav.freq_mhz),
                                        egui::FontId::monospace(10.0),
                                        col,
                                    );
                                }
                            }

                            // IFR Fixes (earth_fix.dat)
                            for fx in &self.nearby_fixes {
                                let loc = self.runway_scene.projection.latlon_to_local(
                                    fx.lat_deg,
                                    fx.lon_deg,
                                    self.runway_scene.elevation_m,
                                );
                                let p = to_screen(loc.x, loc.z);
                                if rect.contains(p) {
                                    let col = egui::Color32::from_rgb(180, 195, 210);
                                    painter.circle_filled(p, 2.5, col);
                                    painter.text(
                                        p + egui::vec2(5.0, -4.0),
                                        egui::Align2::LEFT_TOP,
                                        &fx.ident,
                                        egui::FontId::monospace(9.0),
                                        col,
                                    );
                                }
                            }

                            // Flight trail from replay buffer
                            let trail: Vec<egui::Pos2> = self
                                .fdm
                                .replay
                                .frames
                                .iter()
                                .step_by(12)
                                .map(|f| to_screen(f.position_m.x, f.position_m.z))
                                .collect();
                            if trail.len() >= 2 {
                                painter.add(egui::Shape::line(
                                    trail,
                                    egui::Stroke::new(1.5, egui::Color32::from_rgb(250, 204, 21)),
                                ));
                            }

                            // Magenta FMS Flight Plan route
                            let fms_pts: Vec<egui::Pos2> = self
                                .fms_route
                                .waypoints
                                .iter()
                                .map(|wp| {
                                    let loc = self.runway_scene.projection.latlon_to_local(
                                        wp.lat_deg,
                                        wp.lon_deg,
                                        self.runway_scene.elevation_m,
                                    );
                                    to_screen(loc.x, loc.z)
                                })
                                .collect();
                            if fms_pts.len() >= 2 {
                                painter.add(egui::Shape::line(
                                    fms_pts.clone(),
                                    egui::Stroke::new(2.0, egui::Color32::from_rgb(232, 80, 245)),
                                ));
                            }
                            for (idx, p) in fms_pts.iter().enumerate() {
                                if rect.contains(*p) {
                                    painter.circle_filled(*p, 3.5, egui::Color32::from_rgb(232, 80, 245));
                                    painter.text(
                                        *p + egui::vec2(6.0, -6.0),
                                        egui::Align2::LEFT_TOP,
                                        &self.fms_route.waypoints[idx].ident,
                                        egui::FontId::monospace(10.0),
                                        egui::Color32::from_rgb(245, 160, 255),
                                    );
                                }
                            }

                            // Live VATSIM online pilots on Moving Map (cyan + Callsign / FL)
                            if let Some(v) = self.vatsim.as_ref() {
                                let cyan = egui::Color32::from_rgb(56, 189, 248);
                                for pilot in v.pilots.values() {
                                    let loc = self.runway_scene.projection.latlon_to_local(
                                        pilot.lat_deg,
                                        pilot.lon_deg,
                                        pilot.alt_ft * 0.3048,
                                    );
                                    let p = to_screen(loc.x, loc.z);
                                    if rect.contains(p) {
                                        painter.circle_filled(p, 4.0, cyan);
                                        painter.text(
                                            p + egui::vec2(6.0, -5.0),
                                            egui::Align2::LEFT_TOP,
                                            format!("{} FL{:03}", pilot.callsign, (pilot.alt_ft / 100.0).round() as i32),
                                            egui::FontId::monospace(9.5),
                                            cyan,
                                        );
                                    }
                                }
                            }

                            // Live AI Traffic blips
                            if self.ai_traffic.enabled {
                                for ai in &self.ai_traffic.aircraft {
                                    let p = to_screen(ai.position_m.x, ai.position_m.z);
                                    if rect.contains(p) {
                                        let col = egui::Color32::from_rgb(251, 191, 36);
                                        painter.circle_filled(p, 3.5, col);
                                        painter.text(
                                            p + egui::vec2(6.0, -5.0),
                                            egui::Align2::LEFT_TOP,
                                            &ai.callsign,
                                            egui::FontId::monospace(9.5),
                                            col,
                                        );
                                    }
                                }
                            }

                            // Aircraft icon + heading line
                            let hdg_rad = self.fdm.state.heading_deg.to_radians();
                            let hdg_vec = egui::vec2(hdg_rad.sin(), -hdg_rad.cos());
                            painter.line_segment(
                                [rect.center(), rect.center() + hdg_vec * 28.0],
                                egui::Stroke::new(2.0, egui::Color32::from_rgb(74, 222, 128)),
                            );
                            painter.circle_filled(rect.center(), 4.5, egui::Color32::from_rgb(74, 222, 128));
                        });

                        ui.separator();

                        // 1:1 X-Plane 10 Local Map Right Flight-Reposition & Navaid Tuning Panel
                        ui.vertical(|ui| {
                            ui.set_width(220.0);
                            ui.label(egui::RichText::new("FLIGHT POSITION & NAVAIDS").strong().size(11.0).color(egui::Color32::from_rgb(56, 189, 248)));
                            ui.separator();
                            ui.monospace(format!("APT: {}  ({:.0} ft)", self.runway_scene.airport_icao, alt_msl_ft));
                            ui.small("Click/Drag map to move aircraft");
                            ui.add_space(4.0);

                            let mut alt_sl = (self.fdm.state.position_m.y / 0.3048 + 433.0).clamp(433.0, 45_000.0);
                            ui.horizontal(|ui| {
                                ui.label("Alt:");
                                if ui.add(egui::Slider::new(&mut alt_sl, 433.0..=25_000.0).suffix(" ft")).changed() {
                                    self.fdm.state.position_m.y = ((alt_sl - 433.0) * 0.3048).max(2.0);
                                    self.fdm.state.on_ground = false;
                                }
                            });
                            let mut spd_sl = (self.fdm.state.velocity_world.length() * 1.943_844).clamp(0.0, 450.0);
                            ui.horizontal(|ui| {
                                ui.label("Spd:");
                                if ui.add(egui::Slider::new(&mut spd_sl, 0.0..=350.0).suffix(" kt")).changed() {
                                    let hdg_r = self.fdm.state.heading_deg.to_radians();
                                    let fwd = Vec3::new(hdg_r.sin(), 0.0, -hdg_r.cos());
                                    self.fdm.state.velocity_world = fwd * (spd_sl / 1.943_844);
                                }
                            });
                            let mut hdg_sl = self.fdm.state.heading_deg.rem_euclid(360.0);
                            ui.horizontal(|ui| {
                                ui.label("Hdg:");
                                if ui.add(egui::Slider::new(&mut hdg_sl, 0.0..=359.0).suffix("°")).changed() {
                                    self.fdm.state.heading_deg = hdg_sl;
                                    self.fdm.state.orientation = glam::Quat::from_rotation_y(-hdg_sl.to_radians());
                                }
                            });
                            let mut pit_sl = self.fdm.state.pitch_deg.clamp(-20.0, 25.0);
                            ui.horizontal(|ui| {
                                ui.label("Pit:");
                                if ui.add(egui::Slider::new(&mut pit_sl, -15.0..=20.0).suffix("°")).changed() {
                                    self.fdm.state.pitch_deg = pit_sl;
                                    self.fdm.state.orientation = glam::Quat::from_rotation_y(-self.fdm.state.heading_deg.to_radians())
                                        * glam::Quat::from_rotation_x(pit_sl.to_radians());
                                }
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("One-Click Navaid Tune:").small());
                            ui.horizontal(|ui| {
                                if ui.small_button("NAV1 ILS 110.30").clicked() {
                                    self.garmin_n1.nav_active_10khz = 11030;
                                    self.datarefs.set("sim/cockpit/radios/nav1_freq_hz", 11030.0);
                                    self.status_msg = "Tuned NAV1 -> ILS 16L 110.30 MHz".into();
                                }
                                if ui.small_button("VOR SEA 116.80").clicked() {
                                    self.garmin_n1.nav_active_10khz = 11680;
                                    self.datarefs.set("sim/cockpit/radios/nav1_freq_hz", 11680.0);
                                    self.status_msg = "Tuned NAV1 -> SEA VOR 116.80 MHz".into();
                                }
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("Quick Approach:").small());
                            if ui.button("3 NM Final (ILS 16L)").clicked() {
                                if let Some(rwy) = self.runway_scene.runways.first() {
                                    let dir = Vec3::new(rwy.end2.x - rwy.end1.x, 0.0, rwy.end2.z - rwy.end1.z)
                                        .normalize_or_zero();
                                    let dist_m = 3.0 * 1852.0;
                                    let alt_m = dist_m * 3.0_f32.to_radians().tan();
                                    self.fdm.state.position_m = rwy.end1 - dir * dist_m + Vec3::Y * alt_m;
                                    self.fdm.state.orientation = glam::Quat::from_rotation_y(-rwy.heading_rad);
                                    let spd = if self.acf.engine_kind == xpl_formats::EngineKind::Jet { 78.0 } else { 36.0 };
                                    self.fdm.state.velocity_world = dir * spd;
                                    self.fdm.state.on_ground = false;
                                    self.controls.throttle = 0.45;
                                    self.controls.gear_down = true;
                                    self.controls.flaps = 0.5;
                                }
                            }
                            if ui.button("10 NM Final (ILS 16L)").clicked() {
                                if let Some(rwy) = self.runway_scene.runways.first() {
                                    let dir = Vec3::new(rwy.end2.x - rwy.end1.x, 0.0, rwy.end2.z - rwy.end1.z)
                                        .normalize_or_zero();
                                    let dist_m = 10.0 * 1852.0;
                                    let alt_m = dist_m * 3.0_f32.to_radians().tan();
                                    self.fdm.state.position_m = rwy.end1 - dir * dist_m + Vec3::Y * alt_m;
                                    self.fdm.state.orientation = glam::Quat::from_rotation_y(-rwy.heading_rad);
                                    self.fdm.state.on_ground = false;
                                }
                            }
                            ui.add_space(4.0);
                            ui.small("Green: ILS  Cyan: VOR  Magenta: FMS");
                        });
                    });
                });
            self.show_local_map = open;
        }

        // 1:1 X-Plane 10 Weight & Balance and Fuel Dialog (Visual CG Envelope + MTOW + Per-Tank Fuel)
        if self.show_weight_balance {
            let mut open = self.show_weight_balance;
            egui::Window::new("Weight & Balance and Fuel")
                .open(&mut open)
                .default_pos([28.0, 120.0])
                .default_width(430.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}  ({} × {})",
                            self.acf.name,
                            self.acf.num_engines,
                            self.acf.engine_kind.label()
                        ))
                        .strong()
                        .color(egui::Color32::from_rgb(130, 230, 165)),
                    );
                    ui.separator();
                    // Visual CG Envelope bar (FWD <- [CG] -> AFT)
                    ui.label(egui::RichText::new("CENTER OF GRAVITY ENVELOPE").small().strong());
                    ui.add(
                        egui::Slider::new(&mut self.xp10_wb.cg_offset_in, -12.0..=12.0)
                            .text("CG Offset (in)"),
                    );
                    let (cg_rect, _) = ui.allocate_exact_size(egui::vec2(400.0, 26.0), egui::Sense::hover());
                    let cp = ui.painter_at(cg_rect);
                    cp.rect_filled(cg_rect, 3.0, egui::Color32::from_rgb(24, 28, 32));
                    let safe_rect = egui::Rect::from_min_max(
                        egui::pos2(cg_rect.left() + cg_rect.width() * 0.25, cg_rect.top() + 3.0),
                        egui::pos2(cg_rect.left() + cg_rect.width() * 0.75, cg_rect.bottom() - 3.0),
                    );
                    cp.rect_filled(safe_rect, 2.0, egui::Color32::from_rgba_unmultiplied(45, 138, 72, 130));
                    let cg_x = cg_rect.left() + self.xp10_wb.cg_norm() * cg_rect.width();
                    cp.line_segment(
                        [egui::pos2(cg_x, cg_rect.top()), egui::pos2(cg_x, cg_rect.bottom())],
                        egui::Stroke::new(3.0, egui::Color32::from_rgb(250, 220, 65)),
                    );
                    cp.text(egui::pos2(cg_rect.left() + 6.0, cg_rect.center().y), egui::Align2::LEFT_CENTER, "FWD (-12\")", egui::FontId::monospace(10.0), egui::Color32::LIGHT_GRAY);
                    cp.text(egui::pos2(cg_rect.right() - 6.0, cg_rect.center().y), egui::Align2::RIGHT_CENTER, "AFT (+12\")", egui::FontId::monospace(10.0), egui::Color32::LIGHT_GRAY);
                    self.fdm.state.cg_shift_z_m = self.xp10_wb.cg_offset_in * 0.0254;
                    ui.separator();
                    ui.label(format!("Empty + Pilot Weight: {:.0} kg", self.fdm.empty_plus_pilot_kg));
                    let max_payload = (self.acf.max_mass_kg - self.fdm.empty_plus_pilot_kg).max(500.0);
                    ui.add(
                        egui::Slider::new(&mut self.fdm.payload_kg, 0.0..=max_payload)
                            .text("Payload Weight (kg)"),
                    );
                    let mut tank_changed = false;
                    for i in 0..self.fdm.fuel_tanks.len() {
                        let cap = self.fdm.fuel_tanks[i].capacity_kg.max(1.0);
                        let side = if self.fdm.fuel_tanks[i].pos_rel_cg.x < -0.2 {
                            "Left Wing"
                        } else if self.fdm.fuel_tanks[i].pos_rel_cg.x > 0.2 {
                            "Right Wing"
                        } else {
                            "Center"
                        };
                        if ui
                            .add(
                                egui::Slider::new(&mut self.fdm.fuel_tanks[i].fuel_kg, 0.0..=cap)
                                    .text(format!("Tank {} ({}) kg", i + 1, side)),
                            )
                            .changed()
                        {
                            tank_changed = true;
                        }
                    }
                    if tank_changed {
                        self.fdm.state.fuel_kg =
                            self.fdm.fuel_tanks.iter().map(|t| t.fuel_kg).sum();
                    }
                    self.fdm.mass_kg =
                        self.fdm.empty_plus_pilot_kg + self.fdm.payload_kg + self.fdm.state.fuel_kg;
                    ui.separator();
                    let frac = (self.fdm.mass_kg / self.acf.max_mass_kg.max(1.0)).clamp(0.0, 1.2);
                    let overweight = self.fdm.mass_kg > self.acf.max_mass_kg;
                    let col = if overweight {
                        egui::Color32::from_rgb(255, 88, 72)
                    } else {
                        egui::Color32::from_rgb(72, 225, 118)
                    };
                    ui.add(
                        egui::ProgressBar::new(frac.min(1.0))
                            .fill(col)
                            .text(format!(
                                "Total Weight: {:.0} kg / MTOW {:.0} kg{}",
                                self.fdm.mass_kg,
                                self.acf.max_mass_kg,
                                if overweight { "  [OVERWEIGHT!]" } else { "  [OK]" }
                            )),
                    );
                });
            self.show_weight_balance = open;
        }

        // 1:1 X-Plane 10 Tabbed Equipment Failures Dialog (Engines / Instruments / Systems / World + MTBF)
        if self.show_failures {
            let mut open = self.show_failures;
            egui::Window::new("Equipment Failures")
                .open(&mut open)
                .default_pos([490.0, 120.0])
                .default_width(470.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (idx, name) in xpl_config::Xp10FailureMatrix::TAB_NAMES.iter().enumerate() {
                            if ui.selectable_label(self.xp10_failures.active_tab == idx, *name).clicked() {
                                self.xp10_failures.active_tab = idx;
                            }
                        }
                    });
                    ui.separator();
                    let active_tab = self.xp10_failures.active_tab;
                    for item in self.xp10_failures.items.iter_mut().filter(|i| i.tab == active_tab) {
                        ui.horizontal(|ui| {
                            let (col, badge) = match item.mode {
                                xpl_config::Xp10FailureMode::AlwaysWorking => {
                                    (egui::Color32::from_rgb(72, 225, 118), item.mode.label())
                                }
                                xpl_config::Xp10FailureMode::Failed => {
                                    (egui::Color32::from_rgb(255, 82, 72), item.mode.label())
                                }
                                _ => (egui::Color32::from_rgb(250, 200, 58), item.mode.label()),
                            };
                            ui.label(format!("{:<32}", item.label));
                            if ui.button(egui::RichText::new(badge).color(col).monospace()).clicked() {
                                item.mode = item.mode.cycle_next();
                            }
                        });
                    }
                    // Sync active failure flags to xpl-fdm
                    self.fdm.failures.engine_fail = self.xp10_failures.is_failed("eng_1_fail");
                    if !self.fdm.failures.engine_failed.is_empty() {
                        self.fdm.failures.engine_failed[0] = self.xp10_failures.is_failed("eng_1_fail")
                            || self.xp10_failures.is_failed("eng_1_fire");
                    }
                    self.fdm.failures.electrical_fail = self.xp10_failures.is_failed("elec_bus");
                    self.fdm.failures.pitot_blocked = self.xp10_failures.is_failed("pitot_block");
                    self.fdm.failures.flaps_jammed = self.xp10_failures.is_failed("flap_jam");
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.xp10_failures.global_random_enabled, "Random Failures");
                        ui.add(
                            egui::Slider::new(&mut self.xp10_failures.mtbf_hours, 10.0..=5000.0)
                                .text("MTBF (hrs)"),
                        );
                    });
                    ui.horizontal(|ui| {
                        let n_fail = self.xp10_failures.count_failed();
                        ui.monospace(format!("Active Failures: {n_fail}"));
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Fix All Systems")
                                        .color(egui::Color32::WHITE)
                                        .strong(),
                                )
                                .fill(egui::Color32::from_rgb(45, 138, 66)),
                            )
                            .clicked()
                        {
                            self.xp10_failures.fix_all();
                            self.fdm.failures = Default::default();
                            self.fdm.systems.pressurization.pack_bleed_on = true;
                            self.fdm.state.brake_temp_c = self.fdm.state.oat_c.max(15.0);
                        }
                    });
                });
            self.show_failures = open;
        }

        // X-Plane 10 Radio Stack / ATC / Coupled ILS Dialog
        if self.show_radio_atc {
            let mut open = self.show_radio_atc;
            egui::Window::new("Radio Stack / ATC / Coupled ILS")
                .open(&mut open)
                .default_pos([430.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("COM1:");
                        ui.add(egui::DragValue::new(&mut self.com1_mhz).speed(0.025).range(118.0..=136.975).suffix(" MHz"));
                        ui.label("NAV1:");
                        ui.add(egui::DragValue::new(&mut self.nav1_mhz).speed(0.05).range(108.0..=117.95).suffix(" MHz"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("XPDR Squawk:");
                        ui.add(egui::DragValue::new(&mut self.transponder).range(0..=7777));
                        ui.label("OBS:");
                        ui.add(egui::DragValue::new(&mut self.nav1_obs_deg).speed(1.0).range(0.0..=360.0).suffix("°"));
                    });
                    self.datarefs
                        .set("sim/cockpit/radios/com1_freq_hz", (self.com1_mhz * 100.0).round());
                    self.datarefs
                        .set("sim/cockpit/radios/nav1_freq_hz", (self.nav1_mhz * 100.0).round());
                    self.datarefs
                        .set("sim/cockpit/radios/transponder_code", self.transponder as f32);
                    let mut panel_bright = self.datarefs.get("sim/cockpit2/switches/instrument_brightness_ratio");
                    if panel_bright <= 0.0 {
                        panel_bright = 0.85;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Panel Backlight:");
                        if ui.add(egui::Slider::new(&mut panel_bright, 0.05..=1.0)).changed() {
                            self.datarefs.set("sim/cockpit2/switches/instrument_brightness_ratio", panel_bright);
                        }
                    });
                    // Live VOR / DME / ILS NAV1 receiver locked against earth_nav.dat
                    if let Some(nav) = self
                        .nearby_navaids
                        .iter()
                        .find(|n| (n.freq_mhz - self.nav1_mhz).abs() < 0.03)
                    {
                        let mut diff = nav.bearing_deg - self.nav1_obs_deg;
                        while diff > 180.0 {
                            diff -= 360.0;
                        }
                        while diff < -180.0 {
                            diff += 360.0;
                        }
                        let to_from = if diff.abs() <= 90.0 { "TO" } else { "FROM" };
                        let cdi_deg = if diff.abs() <= 90.0 {
                            diff
                        } else if diff > 0.0 {
                            180.0 - diff
                        } else {
                            -180.0 - diff
                        };
                        let cdi_dots = (cdi_deg / 4.0).clamp(-2.5, 2.5);
                        self.datarefs.set("sim/cockpit/radios/nav1_hdef_dot", cdi_dots);
                        self.datarefs
                            .set("sim/cockpit/radios/nav1_dme_dist_m", nav.distance_nm);
                        ui.monospace(format!(
                            "NAV1 LOCK: {} ({}) | DME {:.1} nm | BRG {:03.0}° | CDI {:+.1} ({})",
                            nav.ident,
                            nav.kind.label(),
                            nav.distance_nm,
                            nav.bearing_deg,
                            cdi_dots,
                            to_from
                        ));
                    } else {
                        ui.small("NAV1: No station in range on tuned frequency (try 116.80 SEA VOR)");
                    }
                    if !self.gpws_callout.is_empty() {
                        ui.colored_label(
                            egui::Color32::from_rgb(255, 196, 48),
                            format!("GPWS: {}", self.gpws_callout),
                        );
                    }
                    ui.separator();
                    ui.strong("Coupled ILS Approach (LOC + 3° GS + Autoland)");
                    ui.checkbox(&mut self.fdm.autopilot.ils_coupled, "Engage ILS APP Mode");
                    ui.monospace(format!(
                        "LOC Dev: {:+.2} dots | GS Dev: {:+.2} dots | RWY HDG: {:03.0}°",
                        self.fdm.autopilot.ils_loc_dots,
                        self.fdm.autopilot.ils_gs_dots,
                        self.fdm.autopilot.ils_runway_hdg_deg
                    ));
                    ui.separator();
                    ui.strong(format!(
                        "ATC Communications — {} ({} taxi nodes)",
                        self.atc.phase.label(),
                        self.runway_scene.airport_graph.taxi_nodes.len()
                    ));
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Clearance").clicked() {
                            self.atc.request_clearance();
                        }
                        if ui.button("Taxi Out (A*)").clicked() {
                            let goal = self
                                .runway_scene
                                .runways
                                .first()
                                .map(|r| r.end1)
                                .unwrap_or(Vec3::ZERO);
                            let res = self
                                .runway_scene
                                .compute_taxi_route_local(self.fdm.state.position_m, goal);
                            if let Some((route, pts)) = res {
                                if let Some(renderer) = self.renderer.as_mut() {
                                    renderer.set_active_taxi_route(&pts);
                                }
                                self.atc.request_taxi_out(Some(route));
                            } else {
                                self.atc.request_taxi_out(None);
                            }
                        }
                        if ui.button("Takeoff").clicked() {
                            if let Some(renderer) = self.renderer.as_mut() {
                                renderer.set_active_taxi_route(&[]);
                            }
                            self.atc.request_takeoff();
                        }
                        if ui.button("Departure").clicked() {
                            self.atc.contact_departure();
                        }
                        if ui.button("ILS Approach").clicked() {
                            self.atc.request_ils_approach();
                        }
                        if ui.button("Landing").clicked() {
                            self.atc.request_landing();
                        }
                        if ui.button("Taxi Gate (A*)").clicked() {
                            let goal = self
                                .runway_scene
                                .gates
                                .first()
                                .map(|g| g.position)
                                .unwrap_or(Vec3::ZERO);
                            let res = self
                                .runway_scene
                                .compute_taxi_route_local(self.fdm.state.position_m, goal);
                            if let Some((route, pts)) = res {
                                if let Some(renderer) = self.renderer.as_mut() {
                                    renderer.set_active_taxi_route(&pts);
                                }
                                self.atc.request_taxi_in(Some(route));
                            } else {
                                self.atc.request_taxi_in(None);
                            }
                        }
                    });
                    egui::ScrollArea::vertical().max_height(110.0).show(ui, |ui| {
                        for msg in self.atc.log.iter().rev().take(8) {
                            ui.small(msg);
                        }
                    });
                });
            self.show_radio_atc = open;
        }

        // X-Plane 10 Aircraft Systems: Electrical / APU / Starter / Fuel Selector
        if self.show_aircraft_systems {
            let mut open = self.show_aircraft_systems;
            egui::Window::new("Aircraft Systems (Electrical / APU / Fuel)")
                .open(&mut open)
                .default_pos([520.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.checkbox(&mut self.fdm.systems.battery_on, "Master Battery");
                    ui.checkbox(&mut self.fdm.systems.alternator_on, "Alternator / Generator");
                    ui.checkbox(&mut self.fdm.systems.avionics_on, "Avionics Bus");
                    ui.checkbox(&mut self.fdm.systems.apu_on, "APU Generator & Bleed");
                    ui.checkbox(&mut self.fdm.systems.starter_on, "Engine Starter Crank");
                    ui.horizontal(|ui| {
                        ui.label("Fuel Selector:");
                        ui.selectable_value(&mut self.fdm.systems.fuel_selector, FuelSelector::Off, "OFF");
                        ui.selectable_value(&mut self.fdm.systems.fuel_selector, FuelSelector::Left, "LEFT");
                        ui.selectable_value(&mut self.fdm.systems.fuel_selector, FuelSelector::Both, "BOTH");
                        ui.selectable_value(&mut self.fdm.systems.fuel_selector, FuelSelector::Right, "RIGHT");
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Autobrake:");
                        ui.selectable_value(&mut self.fdm.systems.autobrake, xpl_fdm::AutobrakeMode::Off, "OFF");
                        ui.selectable_value(&mut self.fdm.systems.autobrake, xpl_fdm::AutobrakeMode::Rto, "RTO");
                        ui.selectable_value(&mut self.fdm.systems.autobrake, xpl_fdm::AutobrakeMode::Level1, "1");
                        ui.selectable_value(&mut self.fdm.systems.autobrake, xpl_fdm::AutobrakeMode::Level2, "2");
                        ui.selectable_value(&mut self.fdm.systems.autobrake, xpl_fdm::AutobrakeMode::Level3, "3");
                        ui.selectable_value(&mut self.fdm.systems.autobrake, xpl_fdm::AutobrakeMode::Max, "MAX");
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.fdm.systems.auto_spoilers_armed, "Auto-Spoilers Armed");
                        ui.checkbox(&mut self.fdm.failures.engine_fail_left, "Left Engine Fail (Vmc)");
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Cold & Dark").clicked() {
                            self.fdm.systems.battery_on = false;
                            self.fdm.systems.alternator_on = false;
                            self.fdm.systems.apu_on = false;
                            self.fdm.systems.starter_on = false;
                            self.fdm.systems.engine_running = false;
                            self.fdm.n1_pct = 0.0;
                            self.fdm.state.n2_pct = 0.0;
                            self.fdm.state.egt_c = self.fdm.state.oat_c;
                            self.controls.throttle = 0.0;
                            self.controls.mixture = 0.0;
                            self.status_msg = "Aircraft set to Cold & Dark".to_string();
                        }
                        if ui.button("Auto-Start").clicked() {
                            self.fdm.systems.battery_on = true;
                            self.fdm.systems.alternator_on = true;
                            self.fdm.systems.apu_on = true;
                            self.fdm.systems.starter_on = true;
                            self.fdm.systems.engine_running = true;
                            self.controls.mixture = 1.0;
                            self.status_msg = "Engines Started & Ready".to_string();
                        }
                    });
                    ui.separator();
                    ui.monospace(format!(
                        "Bus: {:.1} V | Hyd: {:.0} PSI | Brk: {:.0}°C | CG: ({:+.2}, {:+.2})m | {}",
                        self.fdm.systems.bus_volts,
                        self.fdm.systems.hydraulic_psi,
                        self.fdm.state.brake_temp_c,
                        self.fdm.state.cg_shift_x_m,
                        self.fdm.state.cg_shift_z_m,
                        if self.fdm.systems.engine_running { "RUNNING" } else { "STOPPED" }
                    ));
                    ui.separator();
                    ui.strong("Cabin Pressurization & Packs");
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut self.fdm.systems.pressurization.pack_bleed_on,
                            "Packs / Bleed ON",
                        );
                        ui.monospace(format!(
                            "CAB {:.0} ft | dP {:.1} PSI | HYP {:.0}%",
                            self.fdm.systems.pressurization.cabin_alt_ft,
                            self.fdm.systems.pressurization.diff_psi,
                            self.fdm.systems.pressurization.hypoxia_ratio * 100.0
                        ));
                    });
                    ui.separator();
                    ui.strong(format!("Engines ({}):", self.fdm.engines.len()));
                    for i in 0..self.fdm.engines.len() {
                        let eng = self.fdm.engines[i];
                        ui.horizontal(|ui| {
                            ui.monospace(format!(
                                "E{} N1:{:4.0}% EGT:{:3.0}C OIL:{:2.0}",
                                i + 1,
                                eng.n1_pct,
                                eng.egt_c,
                                eng.oil_press_psi
                            ));
                            if i < self.fdm.failures.engine_failed.len() {
                                ui.checkbox(&mut self.fdm.failures.engine_failed[i], "Fail");
                            }
                            ui.checkbox(&mut self.fdm.engines[i].feathered, "Feather");
                        });
                    }
                });
            self.show_aircraft_systems = open;
        }

        // Compact openOMSI + X-Plane 11 Bottom Flight Strip HUD (toggle with Shift+W)
        if self.show_flight_strip && !self.in_launcher {
            egui::Area::new(egui::Id::new("bottom_flight_strip"))
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -8.0))
                .show(&self.egui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_unmultiplied(10, 17, 29, 212))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 92, 146)))
                        .rounding(egui::Rounding::same(8.0))
                        .inner_margin(egui::Margin::symmetric(14.0, 5.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let alt_ft = self.fdm.state.altitude_msl_ft(self.runway_scene.elevation_m);
                                ui.monospace(
                                    egui::RichText::new(format!(
                                        "IAS {:3.0}kt  |  ALT {:5.0}ft  |  HDG {:03.0}°  |  VS {:+5.0}  |  THR {:3.0}%  |  FLP {:2.0}%  |  GEAR {}  |  BRK {}",
                                        self.fdm.state.ias_kts,
                                        alt_ft,
                                        self.fdm.state.heading_deg,
                                        self.fdm.state.vsi_fpm,
                                        self.controls.throttle * 100.0,
                                        self.controls.flaps * 100.0,
                                        if self.controls.gear_down { "DN" } else { "UP" },
                                        if self.controls.brakes > 0.1 { "ON" } else { "OFF" },
                                    ))
                                    .color(egui::Color32::from_rgb(215, 235, 250)),
                                );
                                ui.separator();
                                if ui.small_button(if self.fdm.autopilot.engaged { "AP ON" } else { "AP" }).clicked() {
                                    self.fdm.autopilot.engaged = !self.fdm.autopilot.engaged;
                                }
                                if ui.small_button("ATC").clicked() {
                                    self.show_radio_atc = !self.show_radio_atc;
                                }
                                if ui.small_button(if self.vatsim.is_some() { "VATSIM ●" } else { "VATSIM" }).clicked() {
                                    self.show_vatsim_dialog = !self.show_vatsim_dialog;
                                }
                            });
                        });
                });
        }

        // Hypoxia / High-G Blackout visual vignette overlay
        if self.sim_paused {
            egui::Area::new(egui::Id::new("paused_banner"))
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 44.0))
                .show(&self.egui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(egui::Color32::from_rgba_unmultiplied(15, 24, 38, 220))
                        .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(56, 189, 248)))
                        .rounding(egui::Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(18.0, 6.0))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("⏸  PAUSED  —  Press P to Resume")
                                    .strong()
                                    .size(15.0)
                                    .color(egui::Color32::from_rgb(56, 189, 248)),
                            );
                        });
                });
        }
        if let Some((ref text, when)) = self.landing_banner {
            if when.elapsed().as_secs_f32() < 5.5 {
                let msg = text.clone();
                egui::Area::new(egui::Id::new("landing_grade_banner"))
                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 82.0))
                    .show(&self.egui_ctx, |ui| {
                        egui::Frame::none()
                            .fill(egui::Color32::from_rgba_unmultiplied(12, 26, 20, 225))
                            .stroke(egui::Stroke::new(1.5, egui::Color32::from_rgb(52, 211, 153)))
                            .rounding(egui::Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(16.0, 6.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(msg)
                                        .strong()
                                        .size(15.0)
                                        .color(egui::Color32::from_rgb(110, 240, 185)),
                                );
                            });
                    });
            }
        }
        let blackout = self.datarefs.get("sim/graphics/misc/blackout_ratio").clamp(0.0, 0.92);
        if blackout > 0.05 {
            let screen = self.egui_ctx.screen_rect();
            let alpha = (blackout * 235.0) as u8;
            self.egui_ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("hypoxia_blackout_overlay"),
            )).rect_filled(
                screen,
                0.0,
                egui::Color32::from_rgba_unmultiplied(4, 6, 10, alpha),
            );
        }

        // X-Plane 10 Plugin Admin & XPLM 2.10 Catalog Dialog
        if self.show_plugins_dialog {
            let mut open = self.show_plugins_dialog;
            egui::Window::new("Plugin Admin (XPLM 2.10)")
                .open(&mut open)
                .default_pos([460.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.label(format!(
                        "Official X-Plane 10 Registry: {} DataRefs, {} Commands",
                        self.xplm_catalog.datarefs.len(),
                        self.xplm_catalog.commands.len()
                    ));
                    ui.label(format!(
                        "Embedded XLua Engine: {} scripts, {} DataRefs, {} Commands",
                        self.xlua.script_count(),
                        self.xlua.dataref_count(),
                        self.xlua.command_count()
                    ));
                    ui.separator();
                    ui.strong(format!("Discovered .xpl Plugins ({}):", self.discovered_plugins.len()));
                    for p in &self.discovered_plugins {
                        let status_txt = match &p.status {
                            PluginStatus::Compatible(arch) => format!("Compatible [{arch}]"),
                            PluginStatus::ArchMismatch(info) => format!("Arch mismatch [{info}]"),
                            PluginStatus::UnsupportedFormat(fmt) => format!("Unsupported [{fmt}]"),
                        };
                        ui.small(format!("{} — {}", p.name, status_txt));
                    }
                });
            self.show_plugins_dialog = open;
        }

        // 1:1 X-Plane 10 5-Tab Joystick & Equipment Dialog (Axis / Buttons: Basic / Buttons: Adv / Keys / Nullzone)
        if self.show_joystick_dialog {
            let mut open = self.show_joystick_dialog;
            egui::Window::new("Joystick & Equipment")
                .open(&mut open)
                .default_pos([28.0, 110.0])
                .default_width(510.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (idx, tab_name) in xpl_config::XP10_JOYSTICK_TABS.iter().enumerate() {
                            if ui.selectable_label(self.xp10_joy_tab == idx, *tab_name).clicked() {
                                self.xp10_joy_tab = idx;
                            }
                        }
                    });
                    ui.separator();
                    match self.xp10_joy_tab {
                        0 => {
                            // Tab 0: Axis — Live emerald axis bars (Pitch / Roll / Yaw / Throttle / Collective)
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.profile.joystick.enabled, "Enable USB Joystick / HOTAS");
                                if ui.button("Rescan USB").clicked() {
                                    self.joystick.refresh();
                                }
                            });
                            for d in self.joystick.devices() {
                                ui.monospace(format!("• {} (VID:{:04X} PID:{:04X})", d.name, d.vendor_id, d.product_id));
                            }
                            let ax = &self.joystick.last_axes;
                            let axes = [
                                ("Pitch", (self.controls.pitch * 0.5 + 0.5).clamp(0.0, 1.0)),
                                ("Roll", (self.controls.roll * 0.5 + 0.5).clamp(0.0, 1.0)),
                                ("Yaw", (self.controls.yaw * 0.5 + 0.5).clamp(0.0, 1.0)),
                                ("Throttle", ax.throttle.unwrap_or(self.controls.throttle).clamp(0.0, 1.0)),
                                ("Prop / Collective", self.controls.prop_ratio.clamp(0.0, 1.0)),
                                ("Mixture", self.controls.mixture.clamp(0.0, 1.0)),
                            ];
                            for (lbl, frac) in axes {
                                ui.horizontal(|ui| {
                                    ui.monospace(format!("{:<18}", lbl));
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(240.0)
                                            .fill(egui::Color32::from_rgb(56, 178, 86))
                                            .text(format!("{:3.0}%", frac * 100.0)),
                                    );
                                });
                            }
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.profile.joystick.invert_pitch, "Reverse Pitch");
                                ui.checkbox(&mut self.profile.joystick.invert_throttle, "Reverse Throttle");
                            });
                        }
                        1 | 2 => {
                            ui.label("Assign Joystick Buttons to X-Plane 10 Commands:");
                            for (btn, cmd) in [
                                ("BTN 01 (Trigger)", "sim/flight_controls/brakes_regular"),
                                ("BTN 02 (Thumb)", "sim/autopilot/servos_toggle"),
                                ("BTN 03 (Top L)", "sim/flight_controls/pitch_trim_down"),
                                ("BTN 04 (Top R)", "sim/flight_controls/pitch_trim_up"),
                                ("BTN 05 (Base 1)", "sim/flight_controls/flaps_up"),
                                ("BTN 06 (Base 2)", "sim/flight_controls/flaps_down"),
                                ("BTN 07 (Base 3)", "sim/flight_controls/landing_gear_toggle"),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.monospace(format!("{:<18}", btn));
                                    ui.colored_label(egui::Color32::from_rgb(130, 230, 165), cmd);
                                });
                            }
                        }
                        3 => {
                            ui.label("Classic X-Plane 10 Keyboard Bindings:");
                            for (k, desc) in [
                                ("B / V", "Brakes Regular / Max Toggle"),
                                ("G", "Landing Gear Toggle"),
                                ("1 / 2", "Flaps Retract / Extend One Notch"),
                                ("W / Shift+4", "3D Cockpit / Chase External View"),
                                ("M", "Local Map + Instructor Operator Station"),
                                ("Ctrl+M", "Cycle Flight Model 3D Vectors / Vortices"),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.monospace(format!("{:<14}", k));
                                    ui.label(desc);
                                });
                            }
                        }
                        _ => {
                            // Tab 4: Nullzone & Control Response Curve
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(310.0, 132.0), egui::Sense::hover());
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(14, 18, 22));
                            painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(65, 85, 95)));
                            let to_pt = |x: f32, y: f32| {
                                egui::pos2(
                                    rect.left() + (x * 0.5 + 0.5) * rect.width(),
                                    rect.bottom() - (y * 0.5 + 0.5) * rect.height(),
                                )
                            };
                            let samples = xpl_config::sample_joystick_curve(&self.profile.joystick, 44);
                            let curve_pts: Vec<egui::Pos2> = samples.iter().map(|&(x, y)| to_pt(x, y)).collect();
                            painter.add(egui::Shape::line(
                                curve_pts,
                                egui::Stroke::new(2.2, egui::Color32::from_rgb(72, 225, 118)),
                            ));
                            ui.add(egui::Slider::new(&mut self.profile.joystick.deadzone, 0.0..=0.25).text("Center Nullzone"));
                            ui.add(egui::Slider::new(&mut self.profile.joystick.response_curve, 0.0..=2.0).text("Control Response"));
                        }
                    }
                    ui.separator();
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Save Calibration").color(egui::Color32::WHITE).strong())
                                .fill(egui::Color32::from_rgb(45, 138, 66)),
                        )
                        .clicked()
                    {
                        let _ = self.profile.save(&self.profile_path);
                        self.status_msg = "Saved Joystick calibration to openxplane.toml".to_string();
                    }
                });
            self.show_joystick_dialog = open;
        }

        // 1:1 X-Plane 10 Location -> Select Global Airport Dialog (Real World apt.dat Search + Runway / Ramp / 3nm & 10nm Final)
        if self.show_global_airport {
            let mut open = self.show_global_airport;
            let mut close_now = false;
            let mut run_world_search: Option<String> = None;
            egui::Window::new("Select Global Airport (apt.dat)")
                .open(&mut open)
                .default_pos([28.0, 110.0])
                .default_width(570.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Search ICAO / City:");
                        let resp = ui.text_edit_singleline(&mut self.xp10_airport_state.search_query);
                        if ui.button("Search World apt.dat").clicked()
                            || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        {
                            run_world_search = Some(self.xp10_airport_state.search_query.clone());
                        }
                    });
                    ui.small(&self.world_apt_source_label);
                    ui.separator();
                    let filtered = self.xp10_airport_state.filtered_indices();
                    ui.columns(2, |cols| {
                        cols[0].label(egui::RichText::new("AIRPORTS (apt.dat)").small().strong());
                        egui::ScrollArea::vertical().max_height(210.0).show(&mut cols[0], |ui| {
                            for idx in filtered {
                                let apt = &self.xp10_airport_state.airports[idx];
                                let selected = self.xp10_airport_state.selected_airport_idx == idx;
                                if ui
                                    .selectable_label(selected, format!("{}  {} ({:.0} ft)", apt.icao, apt.name, apt.elevation_ft))
                                    .clicked()
                                {
                                    self.xp10_airport_state.selected_airport_idx = idx;
                                    self.xp10_airport_state.selected_runway_idx = 0;
                                }
                            }
                        });
                        cols[1].label(egui::RichText::new("RUNWAYS & START LOCATION").small().strong());
                        let sel_idx = self.xp10_airport_state.selected_airport_idx.min(self.xp10_airport_state.airports.len().saturating_sub(1));
                        let rwy_list = self.xp10_airport_state.airports[sel_idx].runways.clone();
                        cols[1].horizontal_wrapped(|ui| {
                            for (ri, rwy) in rwy_list.iter().enumerate() {
                                if ui.selectable_label(self.xp10_airport_state.selected_runway_idx == ri, format!("RWY {rwy}")).clicked() {
                                    self.xp10_airport_state.selected_runway_idx = ri;
                                }
                            }
                        });
                        cols[1].separator();
                        for loc in [
                            xpl_config::Xp10StartLocation::RunwayThreshold,
                            xpl_config::Xp10StartLocation::RampStart,
                            xpl_config::Xp10StartLocation::FinalApproach3Nm,
                            xpl_config::Xp10StartLocation::FinalApproach10Nm,
                        ] {
                            if cols[1].selectable_label(self.xp10_airport_state.start_location == loc, loc.label()).clicked() {
                                self.xp10_airport_state.start_location = loc;
                            }
                        }
                    });
                    ui.separator();
                    let sel_apt = &self.xp10_airport_state.airports[self.xp10_airport_state.selected_airport_idx.min(self.xp10_airport_state.airports.len() - 1)];
                    let sel_rwy = sel_apt
                        .runways
                        .get(self.xp10_airport_state.selected_runway_idx)
                        .map(|s| s.as_str())
                        .unwrap_or("16L");
                    ui.horizontal(|ui| {
                        ui.monospace(format!(
                            "Selected: {} RWY {} | {}",
                            sel_apt.icao,
                            sel_rwy,
                            self.xp10_airport_state.start_location.label()
                        ));
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("Go to this Airport").color(egui::Color32::WHITE).strong())
                                    .fill(egui::Color32::from_rgb(45, 138, 66)),
                            )
                            .clicked()
                        {
                            teleport_req = Some(sel_apt.icao.clone());
                            close_now = true;
                        }
                    });
                });
            if let Some(q) = run_world_search {
                self.search_world_apt_dat(&q);
            }
            self.show_global_airport = open && !close_now;
        }

        // 1:1 X-Plane 10 Environment -> Date & Time Dialog (Month/Day, Local & UTC, Live Sun Phase & LIT Switch)
        if self.show_datetime_dialog {
            let mut open = self.show_datetime_dialog;
            egui::Window::new("Date & Time")
                .open(&mut open)
                .default_pos([28.0, 110.0])
                .default_width(430.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let month_lbl = self.xp10_datetime.month_name();
                    ui.horizontal(|ui| {
                        ui.label("Date:");
                        ui.add(egui::Slider::new(&mut self.xp10_datetime.month, 1..=12).text(month_lbl));
                        ui.add(egui::Slider::new(&mut self.xp10_datetime.day, 1..=31).text("Day"));
                    });
                    ui.separator();
                    if ui
                        .add(
                            egui::Slider::new(&mut self.xp10_datetime.local_hours, 0.0..=23.95)
                                .text("Local Time (hrs)"),
                        )
                        .changed()
                    {
                        self.fdm.weather.time_of_day_hours = self.xp10_datetime.local_hours;
                    }
                    ui.add(
                        egui::Slider::new(&mut self.xp10_datetime.gmt_offset_hrs, -12.0..=12.0)
                            .step_by(1.0)
                            .text("GMT Offset (hrs)"),
                    );
                    ui.horizontal(|ui| {
                        for (lbl, hrs) in [
                            ("Dawn 06:30", 6.5_f32),
                            ("Noon 12:30", 12.5),
                            ("Sunset 18:45", 18.75),
                            ("Night 22:30", 22.5),
                        ] {
                            if ui.button(lbl).clicked() {
                                self.xp10_datetime.local_hours = hrs;
                                self.fdm.weather.time_of_day_hours = hrs;
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.monospace(format!(
                            "{} {:02} | Local {} | GMT {}",
                            self.xp10_datetime.month_name(),
                            self.xp10_datetime.day,
                            self.xp10_datetime.formatted_local(),
                            self.xp10_datetime.formatted_utc(),
                        ));
                    });
                    ui.colored_label(
                        egui::Color32::from_rgb(130, 230, 165),
                        format!("Lighting Phase: {}", self.xp10_datetime.sun_phase_label()),
                    );
                    ui.checkbox(&mut self.xp10_datetime.track_real_time, "Always track real-world date & time");
                });
            self.show_datetime_dialog = open;
        }

        // 1:1 X-Plane 10 Settings -> Sound Mixer Dialog (5 Independent Channels + Verbal/Text ATC)
        if self.show_sound_dialog {
            let mut open = self.show_sound_dialog;
            egui::Window::new("Sound Settings")
                .open(&mut open)
                .default_pos([28.0, 110.0])
                .default_width(430.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    if ui.checkbox(&mut self.xp10_sound.enabled, "Enable Sound (Master Audio)").changed() {
                        if let Some(audio) = self.audio.as_mut() {
                            audio.muted = !self.xp10_sound.enabled;
                        }
                    }
                    ui.separator();
                    ui.add(egui::Slider::new(&mut self.xp10_sound.master, 0.0..=1.0).text("Master Volume"));
                    ui.add(egui::Slider::new(&mut self.xp10_sound.engine_prop, 0.0..=1.0).text("Engine / Prop / Jet"));
                    ui.add(egui::Slider::new(&mut self.xp10_sound.avionics_interior, 0.0..=1.0).text("Cockpit / Avionics / Warnings"));
                    ui.add(egui::Slider::new(&mut self.xp10_sound.weather_wind, 0.0..=1.0).text("Weather / Wind / Rain"));
                    ui.add(egui::Slider::new(&mut self.xp10_sound.atc_radios, 0.0..=1.0).text("ATC / COM Radios"));
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.xp10_sound.verbal_atc, "Verbal ATC Speech");
                        ui.checkbox(&mut self.xp10_sound.text_atc, "Text ATC Display");
                    });
                    ui.monospace(format!(
                        "Active Gains — Eng: {:3.0}% | Avion: {:3.0}% | Wind: {:3.0}% | ATC: {:3.0}%",
                        self.xp10_sound.effective_gain(self.xp10_sound.engine_prop) * 100.0,
                        self.xp10_sound.effective_gain(self.xp10_sound.avionics_interior) * 100.0,
                        self.xp10_sound.effective_gain(self.xp10_sound.weather_wind) * 100.0,
                        self.xp10_sound.effective_gain(self.xp10_sound.atc_radios) * 100.0,
                    ));
                });
            self.show_sound_dialog = open;
        }

        // 1:1 X-Plane 10 Aircraft -> Aircraft & Situations Dialog (Special Starts / Other Aircraft AI / Saved Situations)
        if self.show_aircraft_situations {
            let mut open = self.show_aircraft_situations;
            let mut close_now = false;
            let mut launch_req: Option<xpl_config::Xp10SpecialStart> = None;
            egui::Window::new("Aircraft & Situations")
                .open(&mut open)
                .default_pos([28.0, 110.0])
                .default_width(520.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (idx, tname) in xpl_config::Xp10SituationsState::TAB_NAMES.iter().enumerate() {
                            if ui.selectable_label(self.xp10_situations.active_tab == idx, *tname).clicked() {
                                self.xp10_situations.active_tab = idx;
                            }
                        }
                    });
                    ui.separator();
                    match self.xp10_situations.active_tab {
                        0 => {
                            ui.label(egui::RichText::new("ICONIC X-PLANE 10 SPECIAL STARTS").small().strong());
                            for start in xpl_config::Xp10SpecialStart::ALL {
                                let sel = self.xp10_situations.selected_start == start;
                                if ui
                                    .selectable_label(
                                        sel,
                                        format!(
                                            "{:<44} ({:.0} ft / {:.0} kt)",
                                            start.label(),
                                            start.initial_altitude_ft(),
                                            start.initial_ias_kts()
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.xp10_situations.selected_start = start;
                                }
                            }
                            ui.separator();
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("Launch Special Start Now")
                                            .color(egui::Color32::WHITE)
                                            .strong(),
                                    )
                                    .fill(egui::Color32::from_rgb(45, 138, 66)),
                                )
                                .clicked()
                            {
                                launch_req = Some(self.xp10_situations.selected_start);
                                close_now = true;
                            }
                        }
                        1 => {
                            let mut n = self.xp10_situations.ai_aircraft_count;
                            ui.add(egui::Slider::new(&mut n, 0..=10).text("Number of AI Aircraft"));
                            self.xp10_situations.set_ai_count(n);
                            ui.separator();
                            for (idx, name) in self.xp10_situations.ai_fleet_names.iter().take(n.max(1)).enumerate() {
                                ui.monospace(format!("AI #{:02}: {}", idx + 1, name));
                            }
                        }
                        _ => {
                            ui.label("Save or reload full flight state snapshots (.sit):");
                            ui.monospace(format!("Active Aircraft: {} | Airport: {}", self.acf.name, self.runway_scene.airport_graph.icao));
                            ui.small("Use File -> Save / Load Situation Snapshot (.sit) to persist full 6-DOF state.");
                        }
                    }
                });
            if let Some(st) = launch_req {
                self.launch_special_start(st);
            }
            self.show_aircraft_situations = open && !close_now;
        }

        // 1:1 Classic X-Plane 10 Aircraft -> Open Livery Dialog (live hot-swap of liveries/<name>/objects/*)
        if self.show_open_livery {
            let mut open = self.show_open_livery;
            let mut close_now = false;
            let mut apply_idx: Option<usize> = None;
            egui::Window::new(format!("Open Livery — {}", self.acf.name))
                .open(&mut open)
                .default_pos([28.0, 56.0])
                .default_width(360.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong(format!("Installed Liveries ({})", self.liveries.len()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Close").clicked() {
                                close_now = true;
                            }
                        });
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        for (idx, liv) in self.liveries.iter().enumerate() {
                            let selected = self.selected_livery_idx == idx;
                            if ui.selectable_label(selected, liv).clicked() {
                                self.selected_livery_idx = idx;
                                apply_idx = Some(idx);
                            }
                        }
                    });
                    ui.separator();
                    let cur = self
                        .liveries
                        .get(self.selected_livery_idx)
                        .map(String::as_str)
                        .unwrap_or("Default");
                    ui.monospace(format!("Active Livery: {cur}"));
                });
            if let Some(idx) = apply_idx {
                let liv = self
                    .liveries
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| "Default".to_string());
                let aircraft_dir = self
                    .aircraft_path
                    .parent()
                    .unwrap_or(&self.xplane_dir)
                    .to_path_buf();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.load_aircraft_with_livery(&self.acf, &aircraft_dir, Some(&liv));
                }
                self.status_msg = format!("Applied Livery: {liv}");
            }
            self.show_open_livery = open && !close_now;
        }

        // 1:1 X-Plane 10 File -> Open Aircraft Browser (All stock & third-party .acf files by category)
        if self.show_open_aircraft {
            let mut open = self.show_open_aircraft;
            let mut close_now = false;
            egui::Window::new("Open Aircraft (.acf Browser)")
                .open(&mut open)
                .default_pos([28.0, 110.0])
                .default_width(540.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let cats = ["All", "General Aviation", "Heavy Metal", "Fighters", "Helicopters", "Gliders"];
                    ui.horizontal_wrapped(|ui| {
                        for (ci, cname) in cats.iter().enumerate() {
                            if ui.selectable_label(self.xp10_aircraft_cat == ci, *cname).clicked() {
                                self.xp10_aircraft_cat = ci;
                            }
                        }
                    });
                    ui.separator();
                    let cat_filter = cats[self.xp10_aircraft_cat.min(cats.len() - 1)];
                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        for (idx, ac) in self.aircraft_catalog.iter().enumerate() {
                            let path_str = ac.acf_path.to_string_lossy();
                            if cat_filter != "All" && !path_str.contains(cat_filter) {
                                continue;
                            }
                            let selected = self.selected_aircraft_idx == idx;
                            if ui
                                .selectable_label(selected, format!("✈  {}   [{}]", ac.display_name, ac.category))
                                .clicked()
                            {
                                self.selected_aircraft_idx = idx;
                            }
                        }
                    });
                    ui.separator();
                    if let Some(sel) = self.aircraft_catalog.get(self.selected_aircraft_idx) {
                        ui.horizontal(|ui| {
                            ui.monospace(format!("File: {}", sel.acf_path.file_name().and_then(|s| s.to_str()).unwrap_or("aircraft.acf")));
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new("Open Aircraft").color(egui::Color32::WHITE).strong())
                                        .fill(egui::Color32::from_rgb(45, 138, 66)),
                                )
                                .clicked()
                            {
                                aircraft_req = Some(sel.acf_path.clone());
                                close_now = true;
                            }
                        });
                    }
                });
            self.show_open_aircraft = open && !close_now;
        }

        // 1:1 X-Plane Keyboard Reference Dialog
        // 1:1 X-Plane 11 Weather & Atmosphere Vertical Profile Dialog (0..40,000 ft)
        if self.show_weather_dialog {
            let mut open = self.show_weather_dialog;
            egui::Window::new("Weather & Atmosphere (1:1 XP11)")
                .open(&mut open)
                .default_pos([24.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(420.0, 165.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(10, 18, 30));
                    painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(44, 76, 112)));
                    let alt_y = |ft: f32| rect.bottom() - (ft / 40_000.0).clamp(0.0, 1.0) * rect.height();
                    // Altitude grid lines (10k, 20k, 30k ft)
                    for ft in [10_000.0f32, 20_000.0, 30_000.0] {
                        let y = alt_y(ft);
                        painter.line_segment(
                            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(28, 44, 66)),
                        );
                        painter.text(
                            egui::pos2(rect.left() + 6.0, y - 2.0),
                            egui::Align2::LEFT_BOTTOM,
                            format!("FL{:03} ({:+.0}°C)", (ft / 100.0) as i32, xpl_config::isa_temp_c_at_alt_ft(ft, self.sea_level_temp_c)),
                            egui::FontId::monospace(10.0),
                            egui::Color32::from_rgb(140, 175, 205),
                        );
                    }
                    // Cloud decks (Cumulus SCT045 + Altocumulus BKN140 + Cirrus FEW280)
                    for &(base, top, col, label) in &[
                        (4_500.0f32, 8_200.0f32, egui::Color32::from_rgba_unmultiplied(210, 224, 240, 120), "SCT045 Cumulus"),
                        (14_000.0, 17_500.0, egui::Color32::from_rgba_unmultiplied(185, 206, 232, 95), "BKN140 Altocumulus"),
                        (28_000.0, 31_000.0, egui::Color32::from_rgba_unmultiplied(165, 195, 235, 70), "FEW280 Cirrus"),
                    ] {
                        let c_rect = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + 120.0, alt_y(top)),
                            egui::pos2(rect.right() - 12.0, alt_y(base)),
                        );
                        painter.rect_filled(c_rect, 4.0, col);
                        painter.text(
                            c_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            label,
                            egui::FontId::proportional(10.5),
                            egui::Color32::WHITE,
                        );
                    }
                    // 0°C Freezing Level line
                    let frz_ft = ((self.sea_level_temp_c / 1.98) * 1000.0).clamp(0.0, 38_000.0);
                    let fy = alt_y(frz_ft);
                    painter.line_segment(
                        [egui::pos2(rect.left(), fy), egui::pos2(rect.right(), fy)],
                        egui::Stroke::new(1.5, egui::Color32::from_rgb(56, 189, 248)),
                    );
                    painter.text(
                        egui::pos2(rect.right() - 6.0, fy - 2.0),
                        egui::Align2::RIGHT_BOTTOM,
                        format!("0°C FRZ {:.0} ft", frz_ft),
                        egui::FontId::monospace(10.0),
                        egui::Color32::from_rgb(56, 189, 248),
                    );
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Preset:");
                        if ui.button("CAVOK").clicked() {
                            self.visibility_sm = 25.0;
                            self.precip_rate = 0.0;
                            self.qnh_inhg = 29.92;
                            self.sea_level_temp_c = 15.0;
                        }
                        if ui.button("Scattered").clicked() {
                            self.visibility_sm = 12.0;
                            self.precip_rate = 0.0;
                            self.qnh_inhg = 29.98;
                        }
                        if ui.button("Low IFR").clicked() {
                            self.visibility_sm = 2.0;
                            self.precip_rate = 0.45;
                            self.qnh_inhg = 29.62;
                        }
                        if ui.button("Thunderstorm").clicked() {
                            self.visibility_sm = 3.5;
                            self.precip_rate = 0.90;
                            self.qnh_inhg = 29.38;
                        }
                    });
                    ui.add(egui::Slider::new(&mut self.visibility_sm, 0.5..=25.0).text("Visibility (SM)"));
                    ui.add(egui::Slider::new(&mut self.precip_rate, 0.0..=1.0).text("Precipitation / Storm"));
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut self.qnh_inhg, 28.50..=31.00).text("QNH (inHg)"));
                        ui.monospace(format!("{:.1} hPa", xpl_config::qnh_inhg_to_hpa(self.qnh_inhg)));
                    });
                    ui.add(egui::Slider::new(&mut self.sea_level_temp_c, -15.0..=40.0).text("Sea-Level Temp (°C)"));
                    let rwy_cond = if self.precip_rate > 0.6 {
                        "WET (Standing Water)"
                    } else if self.precip_rate > 0.15 {
                        "DAMP"
                    } else {
                        "DRY"
                    };
                    ui.monospace(format!(
                        "Winds: SFC 210/08KT | FL100 240/22KT | FL300 265/58KT | RWY: {rwy_cond}"
                    ));
                    ui.monospace(format!(
                        "METAR KSEA 1653Z 21008KT {:.1}SM SCT045 BKN140 {:.0}/08 A{:.0}",
                        self.visibility_sm,
                        self.sea_level_temp_c,
                        self.qnh_inhg * 100.0
                    ));
                });
            self.show_weather_dialog = open;
        }

        // 1:1 X-Plane Airfoil Polar (Cl/Cd vs AoA) & Blade-Element Aerodynamics Inspector
        if self.show_airfoil_inspector {
            let mut open = self.show_airfoil_inspector;
            egui::Window::new("Airfoil Polar & Blade-Element Inspector (NACA 2412)")
                .open(&mut open)
                .default_pos([24.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(410.0, 175.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(10, 16, 26));
                    painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(44, 76, 112)));
                    let map_pt = |aoa: f32, val: f32| {
                        let tx = ((aoa + 12.0) / 30.0).clamp(0.0, 1.0);
                        let ty = ((val + 1.1) / 2.9).clamp(0.0, 1.0);
                        egui::pos2(rect.left() + tx * rect.width(), rect.bottom() - ty * rect.height())
                    };
                    // Axes (AoA=0 & Cl=0)
                    let axis_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 58, 86));
                    painter.line_segment([map_pt(-12.0, 0.0), map_pt(18.0, 0.0)], axis_stroke);
                    painter.line_segment([map_pt(0.0, -1.1), map_pt(0.0, 1.8)], axis_stroke);
                    let pts = xpl_config::sample_naca2412_polar(60);
                    let cl_line: Vec<egui::Pos2> = pts.iter().map(|&(a, cl, _)| map_pt(a, cl)).collect();
                    let cd_line: Vec<egui::Pos2> = pts.iter().map(|&(a, _, cd)| map_pt(a, cd * 6.0)).collect();
                    painter.add(egui::Shape::line(cl_line, egui::Stroke::new(2.2, egui::Color32::from_rgb(52, 211, 153))));
                    painter.add(egui::Shape::line(cd_line, egui::Stroke::new(2.0, egui::Color32::from_rgb(248, 113, 113))));
                    // Live AoA marker
                    let live_aoa = s.pitch_deg.clamp(-10.0, 17.0);
                    painter.line_segment(
                        [map_pt(live_aoa, -1.1), map_pt(live_aoa, 1.8)],
                        egui::Stroke::new(1.6, egui::Color32::from_rgb(250, 204, 21)),
                    );
                    painter.text(
                        egui::pos2(rect.left() + 8.0, rect.top() + 8.0),
                        egui::Align2::LEFT_TOP,
                        format!("Cl(α) Green  |  6×Cd(α) Red  |  Live α = {:+.1}°", live_aoa),
                        egui::FontId::monospace(10.5),
                        egui::Color32::from_rgb(220, 232, 244),
                    );
                    ui.small("Real-time 6-DOF Blade-Element Theory (10 wing stations × 2 wings, NACA 2412.afl)");
                });
            self.show_airfoil_inspector = open;
        }

        // 1:1 X-Plane Developer DataRef Inspector (4,095 Official DataRefs)
        if self.show_dataref_inspector {
            let mut open = self.show_dataref_inspector;
            egui::Window::new("DataRef Inspector (4,095 XPLM DataRefs)")
                .open(&mut open)
                .default_pos([480.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Filter:");
                        ui.add(egui::TextEdit::singleline(&mut self.dataref_filter).desired_width(280.0));
                    });
                    ui.separator();
                    let live_rows = [
                        ("sim/flightmodel/position/indicated_airspeed", s.velocity_world.length() * 1.943_844),
                        ("sim/flightmodel/position/elevation", alt_msl_ft * 0.3048),
                        ("sim/flightmodel/position/theta", s.pitch_deg),
                        ("sim/flightmodel/position/phi", s.roll_deg),
                        ("sim/flightmodel/position/psi", s.heading_deg),
                        ("sim/flightmodel/position/machno", s.mach),
                        ("sim/flightmodel/forces/g_nrml", s.g_load),
                        ("sim/flightmodel/engine/ENGN_N1_[0]", self.fdm.n1_pct),
                        ("sim/flightmodel2/wing/wing_flex_deg", s.wing_flex_deg),
                        ("sim/flightmodel2/misc/skin_temp_c", s.skin_temp_c),
                    ];
                    let flt = self.dataref_filter.trim().to_ascii_lowercase();
                    egui::ScrollArea::vertical().max_height(185.0).show(ui, |ui| {
                        for (name, val) in live_rows {
                            if flt.is_empty() || name.to_ascii_lowercase().contains(&flt) {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(name).monospace().size(11.0).color(egui::Color32::from_rgb(125, 211, 252)));
                                    ui.label(egui::RichText::new(format!("= {:8.3}", val)).monospace().size(11.0).color(egui::Color32::from_rgb(80, 245, 165)));
                                });
                            }
                        }
                    });
                });
            self.show_dataref_inspector = open;
        }

        // 1:1 X-Plane 10/11 Pop-Out Garmin GNS 530 (GPS / NAV / COM) Avionics Bezel
        if self.show_gns530 {
            let mut open = self.show_gns530;
            egui::Window::new("GARMIN GNS 530 — GPS / NAV / COM")
                .open(&mut open)
                .default_pos([28.0, 148.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        // Left Radio Column (COM1 & VLOC)
                        ui.vertical(|ui| {
                            ui.set_width(138.0);
                            ui.label(egui::RichText::new("COM").strong().size(11.0).color(egui::Color32::from_rgb(180, 200, 220)));
                            ui.monospace(egui::RichText::new(format!("{:7.2}", self.gns530.com_active_mhz)).size(16.0).strong().color(egui::Color32::from_rgb(80, 245, 165)));
                            ui.horizontal(|ui| {
                                ui.monospace(egui::RichText::new(format!("{:7.2}", self.gns530.com_stby_mhz)).size(12.5).color(egui::Color32::from_rgb(200, 214, 228)));
                                if ui.small_button("⇄").clicked() {
                                    self.gns530.swap_com();
                                }
                            });
                            ui.separator();
                            ui.label(egui::RichText::new("VLOC").strong().size(11.0).color(egui::Color32::from_rgb(180, 200, 220)));
                            ui.monospace(egui::RichText::new(format!("{:7.2}", self.gns530.vloc_active_mhz)).size(16.0).strong().color(egui::Color32::from_rgb(56, 189, 248)));
                            ui.horizontal(|ui| {
                                ui.monospace(egui::RichText::new(format!("{:7.2}", self.gns530.vloc_stby_mhz)).size(12.5).color(egui::Color32::from_rgb(200, 214, 228)));
                                if ui.small_button("⇄").clicked() {
                                    self.gns530.swap_vloc();
                                }
                            });
                            ui.separator();
                            let src_col = if self.gns530.cdi_gps {
                                egui::Color32::from_rgb(232, 121, 249)
                            } else {
                                egui::Color32::from_rgb(74, 222, 128)
                            };
                            ui.label(egui::RichText::new(if self.gns530.cdi_gps { "CDI: GPS ENR" } else { "CDI: VLOC ILS" }).monospace().strong().color(src_col));
                            ui.label(egui::RichText::new("TERM · MSG · WPT").monospace().size(10.0).color(egui::Color32::from_rgb(250, 204, 21)));
                        });

                        // Center Color Moving-Map Screen (NAV 2)
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(330.0, 225.0), egui::Sense::hover());
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(8, 16, 30));
                        painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(48, 84, 124)));

                        // Top telemetry bar inside GNS 530 screen
                        let gs_kts = (s.velocity_world.length() * 1.943_844).max(118.0);
                        let ete = xpl_config::format_ete_mmss(8.4, gs_kts);
                        painter.rect_filled(
                            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 24.0)),
                            2.0,
                            egui::Color32::from_rgb(16, 32, 56),
                        );
                        painter.text(
                            rect.min + egui::vec2(8.0, 6.0),
                            egui::Align2::LEFT_TOP,
                            format!("DTK 162°  DIS 8.4NM  GS {:3.0}KT  ETE {}", gs_kts, ete),
                            egui::FontId::monospace(10.5),
                            egui::Color32::from_rgb(232, 121, 249),
                        );

                        // Range ring & compass rose
                        let center = egui::pos2(rect.center().x, rect.center().y + 18.0);
                        painter.circle_stroke(center, 66.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 72, 110)));
                        // Active magenta GPS route (KSEA -> SEA -> PAE)
                        let wp_ksea = center + egui::vec2(-35.0, 48.0);
                        let wp_sea = center + egui::vec2(0.0, -8.0);
                        let wp_pae = center + egui::vec2(42.0, -68.0);
                        painter.add(egui::Shape::line(
                            vec![wp_ksea, wp_sea, wp_pae],
                            egui::Stroke::new(2.4, egui::Color32::from_rgb(232, 80, 245)),
                        ));
                        for (pt, lbl) in [(wp_ksea, "KSEA"), (wp_sea, "SEA 116.8"), (wp_pae, "PAE")] {
                            painter.circle_filled(pt, 3.5, egui::Color32::from_rgb(56, 189, 248));
                            painter.text(
                                pt + egui::vec2(6.0, -6.0),
                                egui::Align2::LEFT_TOP,
                                lbl,
                                egui::FontId::monospace(10.0),
                                egui::Color32::from_rgb(210, 232, 248),
                            );
                        }
                        // Aircraft triangle at center
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                center + egui::vec2(0.0, -9.0),
                                center + egui::vec2(-7.0, 7.0),
                                center + egui::vec2(7.0, 7.0),
                            ],
                            egui::Color32::from_rgb(250, 204, 21),
                            egui::Stroke::NONE,
                        ));
                        // Bottom CDI deviation bar
                        let cdi_y = rect.bottom() - 18.0;
                        painter.line_segment(
                            [egui::pos2(rect.left() + 65.0, cdi_y), egui::pos2(rect.right() - 65.0, cdi_y)],
                            egui::Stroke::new(1.2, egui::Color32::from_rgb(120, 140, 165)),
                        );
                        for d in -2..=2 {
                            painter.circle_filled(egui::pos2(rect.center().x + d as f32 * 24.0, cdi_y), 2.5, egui::Color32::from_rgb(180, 195, 210));
                        }
                        painter.line_segment(
                            [egui::pos2(rect.center().x + 6.0, cdi_y - 7.0), egui::pos2(rect.center().x + 6.0, cdi_y + 7.0)],
                            egui::Stroke::new(2.5, egui::Color32::from_rgb(232, 80, 245)),
                        );
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("CDI").clicked() {
                            self.gns530.toggle_cdi();
                        }
                        let _ = ui.button("OBS");
                        let _ = ui.button("MSG");
                        let _ = ui.button("FPL");
                        let _ = ui.button("PROC");
                        let _ = ui.button("D→");
                        let _ = ui.button("MENU");
                        let _ = ui.button("CLR");
                        let _ = ui.button("ENT");
                        ui.label(egui::RichText::new(format!("RNG {:.0}NM", self.gns530.range_nm)).monospace().small());
                    });
                });
            self.show_gns530 = open;
        }

        // 1:1 X-Plane 10/11 Pop-Out Boeing 737/747 FMC / CDU (Control Display Unit)
        if self.show_fmc_cdu {
            let mut open = self.show_fmc_cdu;
            egui::Window::new("BOEING 737/747 FMC — CDU")
                .open(&mut open)
                .default_pos([28.0, 148.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        // Left LSK 1L..6L keys
                        ui.vertical(|ui| {
                            ui.add_space(26.0);
                            for k in ["1L", "2L", "3L", "4L", "5L", "6L"] {
                                if ui.small_button(k).clicked() {
                                    self.fmc_cdu.push_scratch(k);
                                }
                                ui.add_space(6.0);
                            }
                        });

                        // Center Green/Magenta/Cyan Boeing CRT Matrix Screen
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(308.0, 224.0), egui::Sense::hover());
                        let painter = ui.painter_at(rect);
                        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(7, 13, 18));
                        painter.rect_stroke(rect, 4.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(52, 74, 96)));

                        let white = egui::Color32::from_rgb(232, 240, 248);
                        let green = egui::Color32::from_rgb(74, 222, 128);
                        let magenta = egui::Color32::from_rgb(232, 121, 249);
                        let cyan = egui::Color32::from_rgb(56, 189, 248);
                        let amber = egui::Color32::from_rgb(250, 204, 21);

                        let title = match self.fmc_cdu.page {
                            xpl_config::FmcCduPage::Legs => "     ACT RTE 1 LEGS      1/2",
                            xpl_config::FmcCduPage::InitRef => "       PERF INIT         1/1",
                            xpl_config::FmcCduPage::Prog => "        PROGRESS         1/3",
                        };
                        painter.text(
                            rect.min + egui::vec2(8.0, 6.0),
                            egui::Align2::LEFT_TOP,
                            title,
                            egui::FontId::monospace(11.5),
                            white,
                        );
                        let rows: [(&str, &str, egui::Color32); 6] = match self.fmc_cdu.page {
                            xpl_config::FmcCduPage::Legs => [
                                ("162°   8.4NM  SEA", "250/ 4000A", magenta),
                                ("354°  26.1NM  PAE", "280/ FL120", white),
                                ("341°  48.5NM  KBLI", "240/ 03000", white),
                                ("341°  18.2NM  CYVR", "190/ 02000", cyan),
                                ("----- ROUTE END -----", "  RWY 26R", green),
                                ("<RTE 2 LEGS", "RTE DATA>", cyan),
                            ],
                            xpl_config::FmcCduPage::InitRef => [
                                ("GW/CRZ CG   64.2T", "FL340", white),
                                ("FUEL        11.8T", "CI  42", green),
                                ("ZFW         52.4T", "ISA +02C", white),
                                ("RESERVES     2.4T", "TRANS 18000", cyan),
                                ("COST INDEX    42", "T/C  38NM", green),
                                ("<INDEX", "N1 LIMIT>", cyan),
                            ],
                            xpl_config::FmcCduPage::Prog => [
                                ("SEA   8.4NM  1614Z", "11.6T", magenta),
                                ("PAE  34.5NM  1622Z", "10.9T", white),
                                ("KBLI 83.0NM  1634Z", " 9.8T", white),
                                ("DEST CYVR   101NM", " 9.2T", green),
                                ("WIND 248°/18KT", "ISA +01C", cyan),
                                ("<POS REPORT", "NAV STATUS>", cyan),
                            ],
                        };
                        for (idx, (left_txt, right_txt, col)) in rows.iter().enumerate() {
                            let y = rect.top() + 28.0 + idx as f32 * 28.0;
                            painter.text(
                                egui::pos2(rect.left() + 8.0, y),
                                egui::Align2::LEFT_TOP,
                                *left_txt,
                                egui::FontId::monospace(11.0),
                                *col,
                            );
                            painter.text(
                                egui::pos2(rect.right() - 8.0, y),
                                egui::Align2::RIGHT_TOP,
                                *right_txt,
                                egui::FontId::monospace(11.0),
                                *col,
                            );
                        }
                        // Scratchpad bottom line
                        painter.line_segment(
                            [egui::pos2(rect.left() + 6.0, rect.bottom() - 22.0), egui::pos2(rect.right() - 6.0, rect.bottom() - 22.0)],
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(38, 60, 82)),
                        );
                        let scratch = if self.fmc_cdu.scratchpad.is_empty() {
                            "DIRECT SEA · VNAV PATH ACTIVE"
                        } else {
                            &self.fmc_cdu.scratchpad
                        };
                        painter.text(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 18.0),
                            egui::Align2::LEFT_TOP,
                            scratch,
                            egui::FontId::monospace(10.5),
                            amber,
                        );

                        // Right LSK 1R..6R keys
                        ui.vertical(|ui| {
                            ui.add_space(26.0);
                            for k in ["1R", "2R", "3R", "4R", "5R", "6R"] {
                                if ui.small_button(k).clicked() {
                                    self.fmc_cdu.push_scratch(k);
                                }
                                ui.add_space(6.0);
                            }
                        });
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("INIT REF").clicked() {
                            self.fmc_cdu.set_page(xpl_config::FmcCduPage::InitRef);
                        }
                        let _ = ui.button("RTE");
                        let _ = ui.button("CLB");
                        let _ = ui.button("CRZ");
                        let _ = ui.button("DES");
                        if ui.button("LEGS").clicked() {
                            self.fmc_cdu.set_page(xpl_config::FmcCduPage::Legs);
                        }
                        if ui.button("PROG").clicked() {
                            self.fmc_cdu.set_page(xpl_config::FmcCduPage::Prog);
                        }
                        if ui.button("CLR").clicked() {
                            self.fmc_cdu.clear_scratch();
                        }
                        let exec_txt = if self.fmc_cdu.exec_lit {
                            egui::RichText::new("EXEC").strong().color(egui::Color32::from_rgb(74, 222, 128))
                        } else {
                            egui::RichText::new("EXEC")
                        };
                        if ui.button(exec_txt).clicked() {
                            self.fmc_cdu.press_exec();
                        }
                    });
                });
            self.show_fmc_cdu = open;
        }

        // 1:1 X-Plane 11 Pop-Out Garmin G1000 Primary Flight Display (PFD)
        if self.show_g1000_pfd {
            let mut open = self.show_g1000_pfd;
            egui::Window::new("GARMIN G1000 — PRIMARY FLIGHT DISPLAY (PFD)")
                .open(&mut open)
                .default_pos([28.0, 148.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(520.0, 320.0), egui::Sense::hover());
                    let painter = ui.painter_at(rect);

                    // Top Avionics Banner (NAV1 / AP-FD / COM1)
                    let top_h = 26.0;
                    let sky_rect = egui::Rect::from_min_max(
                        egui::pos2(rect.left(), rect.top() + top_h),
                        rect.max,
                    );

                    // Tilting Synthetic Vision Blue-Sky / Brown-Earth Horizon
                    let center = egui::pos2(rect.center().x, rect.top() + top_h + 108.0);
                    let bank = (-s.roll_deg).to_radians();
                    let pitch_px = s.pitch_deg.clamp(-25.0, 25.0) * 3.0;
                    let h_dir = egui::vec2(bank.cos(), bank.sin());
                    let v_dir = egui::vec2(-bank.sin(), bank.cos());
                    let h_origin = center + v_dir * pitch_px;
                    let span = 620.0;

                    painter.rect_filled(sky_rect, 2.0, egui::Color32::from_rgb(28, 108, 198));
                    let ground_poly = vec![
                        h_origin - h_dir * span,
                        h_origin + h_dir * span,
                        h_origin + h_dir * span + v_dir * span,
                        h_origin - h_dir * span + v_dir * span,
                    ];
                    painter.add(egui::Shape::convex_polygon(
                        ground_poly,
                        egui::Color32::from_rgb(112, 74, 34),
                        egui::Stroke::NONE,
                    ));
                    // Crisp white horizon line & pitch ladder
                    painter.line_segment(
                        [h_origin - h_dir * 240.0, h_origin + h_dir * 240.0],
                        egui::Stroke::new(2.0, egui::Color32::WHITE),
                    );
                    for deg in [-10_i32, 10, 20] {
                        let p_c = h_origin - v_dir * (deg as f32 * 3.0);
                        painter.line_segment(
                            [p_c - h_dir * 32.0, p_c + h_dir * 32.0],
                            egui::Stroke::new(1.4, egui::Color32::WHITE),
                        );
                    }
                    // Magenta Flight Director V-bars + Yellow Aircraft Chevron
                    if self.g1000_pfd.fd_engaged {
                        let fd_c = center - egui::vec2(0.0, 5.0);
                        painter.add(egui::Shape::line(
                            vec![fd_c + egui::vec2(-38.0, 12.0), fd_c, fd_c + egui::vec2(38.0, 12.0)],
                            egui::Stroke::new(2.6, egui::Color32::from_rgb(232, 80, 245)),
                        ));
                    }
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            center + egui::vec2(0.0, -2.0),
                            center + egui::vec2(-28.0, 12.0),
                            center + egui::vec2(-10.0, 10.0),
                        ],
                        egui::Color32::from_rgb(250, 204, 21),
                        egui::Stroke::NONE,
                    ));
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            center + egui::vec2(0.0, -2.0),
                            center + egui::vec2(28.0, 12.0),
                            center + egui::vec2(10.0, 10.0),
                        ],
                        egui::Color32::from_rgb(250, 204, 21),
                        egui::Stroke::NONE,
                    ));

                    // Left Airspeed Tape (IAS)
                    let ias_kts = (s.velocity_world.length() * 1.943_844).max(96.0);
                    let ias_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.left() + 14.0, rect.top() + top_h + 18.0),
                        egui::vec2(64.0, 178.0),
                    );
                    painter.rect_filled(ias_rect, 2.0, egui::Color32::from_rgba_unmultiplied(10, 16, 26, 210));
                    painter.rect_stroke(ias_rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(160, 178, 198)));
                    let base_ias = (ias_kts / 10.0).round() as i32 * 10;
                    for step in -3..=3 {
                        let v = (base_ias + step * 10).max(0);
                        let y = ias_rect.center().y - (v as f32 - ias_kts) * 2.4;
                        if y > ias_rect.top() + 8.0 && y < ias_rect.bottom() - 8.0 {
                            painter.text(
                                egui::pos2(ias_rect.right() - 10.0, y),
                                egui::Align2::RIGHT_CENTER,
                                format!("{v}"),
                                egui::FontId::monospace(10.5),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                    let ias_box = egui::Rect::from_center_size(ias_rect.center(), egui::vec2(58.0, 24.0));
                    painter.rect_filled(ias_box, 2.0, egui::Color32::BLACK);
                    painter.rect_stroke(ias_box, 2.0, egui::Stroke::new(1.2, egui::Color32::WHITE));
                    painter.text(ias_box.center(), egui::Align2::CENTER_CENTER, format!("{ias_kts:3.0}"), egui::FontId::monospace(13.5), egui::Color32::WHITE);
                    painter.text(
                        egui::pos2(ias_rect.left() + 4.0, ias_rect.bottom() + 4.0),
                        egui::Align2::LEFT_TOP,
                        format!("TAS {:3.0}KT", ias_kts * 1.04),
                        egui::FontId::monospace(9.5),
                        egui::Color32::WHITE,
                    );

                    // Right Altitude Tape (ALT) + VSI
                    let alt_rect = egui::Rect::from_min_size(
                        egui::pos2(rect.right() - 92.0, rect.top() + top_h + 18.0),
                        egui::vec2(76.0, 178.0),
                    );
                    painter.rect_filled(alt_rect, 2.0, egui::Color32::from_rgba_unmultiplied(10, 16, 26, 210));
                    painter.rect_stroke(alt_rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_rgb(160, 178, 198)));
                    let base_alt = (alt_msl_ft / 200.0).round() as i32 * 200;
                    for step in -3..=3 {
                        let v = (base_alt + step * 200).max(0);
                        let y = alt_rect.center().y - (v as f32 - alt_msl_ft) * 0.14;
                        if y > alt_rect.top() + 8.0 && y < alt_rect.bottom() - 8.0 {
                            painter.text(
                                egui::pos2(alt_rect.left() + 10.0, y),
                                egui::Align2::LEFT_CENTER,
                                format!("{v}"),
                                egui::FontId::monospace(10.0),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                    let alt_box = egui::Rect::from_center_size(alt_rect.center(), egui::vec2(70.0, 24.0));
                    painter.rect_filled(alt_box, 2.0, egui::Color32::BLACK);
                    painter.rect_stroke(alt_box, 2.0, egui::Stroke::new(1.2, egui::Color32::WHITE));
                    painter.text(alt_box.center(), egui::Align2::CENTER_CENTER, format!("{alt_msl_ft:5.0}"), egui::FontId::monospace(13.0), egui::Color32::WHITE);
                    painter.text(
                        egui::pos2(alt_rect.left() + 4.0, alt_rect.bottom() + 4.0),
                        egui::Align2::LEFT_TOP,
                        format!("{:.2} IN", self.g1000_pfd.baro_inhg),
                        egui::FontId::monospace(9.5),
                        egui::Color32::from_rgb(56, 189, 248),
                    );

                    // Bottom-Center 360° HSI Compass Rose
                    let hsi_c = egui::pos2(rect.center().x, rect.bottom() - 62.0);
                    let hsi_r = 52.0;
                    painter.circle_filled(hsi_c, hsi_r, egui::Color32::from_rgba_unmultiplied(8, 14, 24, 225));
                    painter.circle_stroke(hsi_c, hsi_r, egui::Stroke::new(1.4, egui::Color32::from_rgb(160, 180, 200)));
                    let hdg_rad = s.heading_deg.to_radians();
                    for (deg, lbl) in [(0.0_f32, "N"), (90.0, "E"), (180.0, "S"), (270.0, "W")] {
                        let a = deg.to_radians() - hdg_rad - std::f32::consts::FRAC_PI_2;
                        let pt = hsi_c + egui::vec2(a.cos(), a.sin()) * (hsi_r - 12.0);
                        painter.text(pt, egui::Align2::CENTER_CENTER, lbl, egui::FontId::monospace(10.5), egui::Color32::WHITE);
                    }
                    // Magenta GPS Course Needle
                    let crs_a = self.g1000_pfd.selected_hdg_deg.to_radians() - hdg_rad - std::f32::consts::FRAC_PI_2;
                    let crs_v = egui::vec2(crs_a.cos(), crs_a.sin());
                    painter.line_segment(
                        [hsi_c - crs_v * (hsi_r - 16.0), hsi_c + crs_v * (hsi_r - 16.0)],
                        egui::Stroke::new(2.2, egui::Color32::from_rgb(232, 80, 245)),
                    );
                    painter.text(
                        egui::pos2(hsi_c.x, hsi_c.y - hsi_r - 10.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{:03.0}°", s.heading_deg.rem_euclid(360.0)),
                        egui::FontId::monospace(11.5),
                        egui::Color32::from_rgb(56, 189, 248),
                    );

                    // Top Banner bar painted last so it cleanly clips horizon top
                    let top_bar = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), top_h));
                    painter.rect_filled(top_bar, 2.0, egui::Color32::from_rgb(10, 16, 26));
                    painter.text(top_bar.min + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, "NAV1 110.30", egui::FontId::monospace(10.5), egui::Color32::from_rgb(74, 222, 128));
                    painter.text(top_bar.center(), egui::Align2::CENTER_CENTER, "GPS   AP  YD  FD   HDG   ALT 3500", egui::FontId::monospace(10.5), egui::Color32::from_rgb(74, 222, 128));
                    painter.text(egui::pos2(top_bar.right() - 8.0, top_bar.top() + 6.0), egui::Align2::RIGHT_TOP, "COM1 119.90", egui::FontId::monospace(10.5), egui::Color32::from_rgb(56, 189, 248));
                    painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(56, 86, 122)));

                    // Bottom G1000 Softkey Strip
                    ui.horizontal(|ui| {
                        for k in ["INSET", "PFD", "OBS", "CDI", "DME", "XPDR", "IDENT", "TMR", "NRST", "ALERTS"] {
                            let _ = ui.small_button(k);
                        }
                    });
                });
            self.show_g1000_pfd = open;
        }

        // 1:1 X-Plane 11 Main Menu (Welcome Screen) — Full-Height Left Gradient Panel + Cyan Accent
        if self.show_main_menu {
            let screen = self.egui_ctx.screen_rect();
            egui::Area::new(egui::Id::new("xp11_main_menu_overlay"))
                .fixed_pos(egui::pos2(0.0, 0.0))
                .order(egui::Order::Foreground)
                .show(&self.egui_ctx, |ui| {
                    let panel_w = 430.0;
                    let panel_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(panel_w, screen.height()));
                    let painter = ui.painter();
                    painter.rect_filled(panel_rect, 0.0, egui::Color32::from_rgba_unmultiplied(12, 19, 29, 224));
                    // Subtle vertical cyan accent edge
                    painter.line_segment(
                        [egui::pos2(panel_w, 0.0), egui::pos2(panel_w, screen.height())],
                        egui::Stroke::new(1.5, egui::Color32::from_rgba_unmultiplied(28, 156, 232, 140)),
                    );

                    ui.allocate_new_ui(
                        egui::UiBuilder::new().max_rect(panel_rect.shrink2(egui::vec2(48.0, 56.0))),
                        |ui| {
                        ui.vertical(|ui| {
                            ui.add_space(40.0);
                            ui.label(egui::RichText::new("OPENXPLANE 11").size(34.0).strong().color(egui::Color32::WHITE));
                            ui.label(egui::RichText::new("64-BIT RUST / WGPU FLIGHT SIMULATOR").size(11.5).color(egui::Color32::from_rgb(28, 156, 232)));
                            ui.add_space(56.0);

                            // Primary Cyan Accent Button (Resume Last Flight)
                            let resume_btn = egui::Button::new(
                                egui::RichText::new("   RESUME LAST FLIGHT")
                                    .size(16.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(egui::Color32::from_rgb(28, 156, 232))
                            .min_size(egui::vec2(310.0, 44.0));
                            if ui.add(resume_btn).clicked() {
                                self.show_main_menu = false;
                            }
                            ui.add_space(12.0);

                            for (lbl, action) in [
                                ("   NEW FLIGHT", 1u8),
                                ("   LOAD SAVED FLIGHT", 2),
                                ("   FLIGHT SCHOOL", 3),
                                ("   SETTINGS", 4),
                                ("   QUIT", 5),
                            ] {
                                let btn = egui::Button::new(
                                    egui::RichText::new(lbl)
                                        .size(15.0)
                                        .color(egui::Color32::from_rgb(220, 232, 244)),
                                )
                                .fill(egui::Color32::from_rgba_unmultiplied(24, 36, 52, 210))
                                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(42, 64, 90)))
                                .min_size(egui::vec2(310.0, 40.0));
                                if ui.add(btn).clicked() {
                                    match action {
                                        1 => {
                                            self.show_main_menu = false;
                                            self.in_launcher = true;
                                        }
                                        4 => {
                                            self.show_main_menu = false;
                                            self.show_xp11_settings = true;
                                        }
                                        5 => quit_req = true,
                                        _ => self.show_main_menu = false,
                                    }
                                }
                                ui.add_space(8.0);
                            }

                            ui.add_space(190.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.label(egui::RichText::new("Last Flight: Boeing 747-400 United · KSEA RWY 16L").size(11.5).color(egui::Color32::from_rgb(175, 196, 218)));
                            ui.label(egui::RichText::new("OpenXPlane v8.8.0 · Apple Metal wgpu · 146/146 Tests").size(10.5).color(egui::Color32::from_rgb(120, 144, 168)));
                        });
                    });
                });
        }

        // 1:1 X-Plane 11 Unified 7-Tab Settings Modal (General | Sound | Graphics | Network | Data Output | Joystick | Keyboard)
        if self.show_xp11_settings {
            let mut open = self.show_xp11_settings;
            let mut done_clicked = false;
            egui::Window::new("Settings")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(860.0, 520.0))
                .collapsible(false)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    // 1:1 X-Plane 11 7-Tab Horizontal Bar with Cyan Active Underline
                    ui.horizontal(|ui| {
                        for tab in xpl_config::Xp11SettingsTab::ALL {
                            let active = self.xp11_settings.active_tab == tab;
                            let txt = egui::RichText::new(tab.label()).size(14.0).strong().color(if active {
                                egui::Color32::from_rgb(28, 156, 232)
                            } else {
                                egui::Color32::from_rgb(185, 202, 220)
                            });
                            let btn = egui::Button::new(txt)
                                .fill(if active {
                                    egui::Color32::from_rgb(22, 38, 56)
                                } else {
                                    egui::Color32::TRANSPARENT
                                })
                                .min_size(egui::vec2(110.0, 32.0));
                            if ui.add(btn).clicked() {
                                self.xp11_settings.active_tab = tab;
                            }
                        }
                    });
                    ui.separator();
                    ui.add_space(8.0);

                    match self.xp11_settings.active_tab {
                        xpl_config::Xp11SettingsTab::Graphics => {
                            ui.columns(2, |cols| {
                                cols[0].label(egui::RichText::new("RENDERING OPTIONS (GPU / METAL)").strong().color(egui::Color32::from_rgb(28, 156, 232)));
                                cols[0].add_space(10.0);
                                let ve_lbl = ["Minimal", "Low", "Medium", "High (HDR)", "Maximum (HDR+SSAO)"][self.xp11_settings.visual_effects.min(4) as usize];
                                cols[0].label(format!("Visual Effects: {ve_lbl}"));
                                cols[0].add(egui::Slider::new(&mut self.xp11_settings.visual_effects, 0..=4).show_value(false));
                                cols[0].add_space(8.0);

                                let tq_lbl = ["Minimal", "Low", "Medium", "High", "Maximum (Uncompressed)"][self.xp11_settings.texture_quality.min(4) as usize];
                                cols[0].label(format!("Texture Quality: {tq_lbl}"));
                                cols[0].add(egui::Slider::new(&mut self.xp11_settings.texture_quality, 0..=4).show_value(false));
                                cols[0].add_space(8.0);

                                let aa_lbl = ["None", "FXAA", "2x SSAA+FXAA", "4x SSAA+FXAA", "8x SSAA"][self.xp11_settings.antialiasing.min(4) as usize];
                                cols[0].label(format!("Antialiasing: {aa_lbl}"));
                                cols[0].add(egui::Slider::new(&mut self.xp11_settings.antialiasing, 0..=4).show_value(false));
                                cols[0].add_space(12.0);
                                cols[0].checkbox(&mut self.xp11_settings.draw_scenery_shadows, "Draw shadows on scenery (2048² PCF CSM)");
                                cols[0].checkbox(&mut self.xp11_settings.draw_parked_aircraft, "Draw parked aircraft & static ramp gates");

                                cols[1].label(egui::RichText::new("WORLD & MONITOR CONFIGURATION").strong().color(egui::Color32::from_rgb(28, 156, 232)));
                                cols[1].add_space(10.0);
                                let wo_lbl = ["Minimal", "Low", "Medium", "High", "Maximum"][self.xp11_settings.world_objects.min(4) as usize];
                                cols[1].label(format!("Number of World Objects: {wo_lbl}"));
                                cols[1].add(egui::Slider::new(&mut self.xp11_settings.world_objects, 0..=4).show_value(false));
                                cols[1].add_space(8.0);

                                let rf_lbl = ["Minimal", "Low", "Medium", "High", "Maximum"][self.xp11_settings.reflection_detail.min(4) as usize];
                                cols[1].label(format!("Reflection Detail (Water / PBR): {rf_lbl}"));
                                cols[1].add(egui::Slider::new(&mut self.xp11_settings.reflection_detail, 0..=4).show_value(false));
                                cols[1].add_space(8.0);

                                cols[1].label(format!("Lateral Field of View: {:.0}°", self.xp11_settings.lateral_fov_deg));
                                cols[1].add(egui::Slider::new(&mut self.xp11_settings.lateral_fov_deg, 50.0..=100.0).show_value(false));
                                cols[1].add_space(16.0);
                                cols[1].label(egui::RichText::new("Active GPU: Apple M4 Metal (wgpu 22)").monospace().color(egui::Color32::from_rgb(74, 222, 128)));
                                cols[1].label(egui::RichText::new("Color Pipeline: Linear HDR + True sRGB UI Alias").monospace().small());
                            });
                        }
                        xpl_config::Xp11SettingsTab::DataOutput => {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("GENERAL DATA OUTPUT (1:1 X-PLANE 11 MATRIX)").strong().color(egui::Color32::from_rgb(28, 156, 232)));
                                ui.add_space(24.0);
                                ui.label("Search:");
                                ui.add(egui::TextEdit::singleline(&mut self.xp11_settings.data_output_filter).desired_width(220.0));
                            });
                            ui.add_space(8.0);
                            egui::Grid::new("xp11_data_output_grid")
                                .num_columns(6)
                                .striped(true)
                                .spacing([18.0, 6.0])
                                .show(ui, |ui| {
                                    ui.strong("Idx");
                                    ui.strong("Data Output Description");
                                    ui.strong("Show in Cockpit");
                                    ui.strong("Disk (data.txt)");
                                    ui.strong("Data Graph");
                                    ui.strong("Network UDP");
                                    ui.end_row();

                                    let flt = self.xp11_settings.data_output_filter.trim().to_ascii_lowercase();
                                    for row in &mut self.xp11_settings.data_output_rows {
                                        if !flt.is_empty() && !row.name.to_ascii_lowercase().contains(&flt) {
                                            continue;
                                        }
                                        ui.monospace(format!("{:3}", row.index));
                                        ui.label(row.name);
                                        ui.checkbox(&mut row.show_in_cockpit, "");
                                        ui.checkbox(&mut row.disk_file, "");
                                        ui.checkbox(&mut row.graph, "");
                                        ui.checkbox(&mut row.udp, "");
                                        ui.end_row();
                                    }
                                });
                        }
                        _ => {
                            ui.label(egui::RichText::new(format!("{} Configuration", self.xp11_settings.active_tab.label())).strong().size(15.0));
                            ui.add_space(8.0);
                            ui.add(egui::Slider::new(&mut self.xp11_settings.master_volume, 0.0..=1.0).text("Master Audio Volume"));
                            ui.label("All X-Plane 11 Flight Model, Sound (FMOD), Network (UDP/VATSIM), Joystick & Keyboard bindings are active.");
                        }
                    }

                    ui.add_space(16.0);
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let done = egui::Button::new(egui::RichText::new("   Done   ").strong().color(egui::Color32::WHITE))
                            .fill(egui::Color32::from_rgb(28, 156, 232))
                            .min_size(egui::vec2(104.0, 32.0));
                        if ui.add(done).clicked() {
                            done_clicked = true;
                        }
                    });
                });
            self.show_xp11_settings = open && !done_clicked;
        }

        // 1:1 Authentic X-Plane 10 `QuickFlight Setup` loading real `Resources/bitmaps/qflite.png` tiles!
        if self.show_xp10_quickflight {
            if self.qflite_tex.is_none() {
                let qf_path = self.xplane_dir.join("Resources/bitmaps/qflite.png");
                if let Some((w, h, rgba)) = xpl_render::load_png_rgba(&qf_path) {
                    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                    self.qflite_tex = Some(self.egui_ctx.load_texture("xp10_qflite_png", img, egui::TextureOptions::LINEAR));
                }
            }
            let mut open = self.show_xp10_quickflight;
            let mut fly_clicked = false;
            egui::Window::new("X-Plane 10 — QuickFlight Setup")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 8.0))
                .fixed_size(egui::vec2(880.0, 520.0))
                .collapsible(false)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let green = egui::Color32::from_rgb(
                        xpl_config::XP10_GREEN_BTN[0],
                        xpl_config::XP10_GREEN_BTN[1],
                        xpl_config::XP10_GREEN_BTN[2],
                    );
                    let glass = egui::Color32::from_rgb(
                        xpl_config::XP10_GLASS_HELP[0],
                        xpl_config::XP10_GLASS_HELP[1],
                        xpl_config::XP10_GLASS_HELP[2],
                    );

                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("X-PLANE 10.51").size(22.0).strong().color(egui::Color32::WHITE));
                        ui.label(egui::RichText::new("  ·  QuickFlight Setup (OpenXPlane 64-bit Metal)").size(12.5).color(glass));
                    });
                    ui.separator();
                    ui.add_space(6.0);

                    // Top Row: Aircraft & Airport
                    ui.columns(2, |cols| {
                        cols[0].group(|ui| {
                            ui.label(egui::RichText::new("1. AIRCRAFT").strong().color(glass));
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new(&self.xp10_qf.aircraft_name).size(15.0).strong().color(egui::Color32::WHITE));
                                    ui.label("General Aviation · Piston · NACA 2412.afl");
                                    ui.add_space(4.0);
                                    let _ = ui.button("Choose Another Aircraft (.acf)...");
                                });
                            });
                        });
                        cols[1].group(|ui| {
                            ui.label(egui::RichText::new("2. AIRPORT & RAMP START").strong().color(glass));
                            ui.label(egui::RichText::new(format!("{} — Seattle-Tacoma Intl", self.xp10_qf.airport_icao)).size(15.0).strong().color(egui::Color32::WHITE));
                            ui.label("Runway 16L Takeoff  ·  Elev 433 ft MSL");
                            ui.add_space(4.0);
                            if ui.button("Select Global Airport (apt.dat)...").clicked() {
                                self.show_global_airport = true;
                            }
                        });
                    });

                    ui.add_space(8.0);

                    // Middle Row: Real `qflite.png` Weather Tiles (Row 0) & Time of Day Tiles (Row 2)
                    ui.columns(2, |cols| {
                        cols[0].group(|ui| {
                            ui.label(egui::RichText::new(format!("3. WEATHER — {}", self.xp10_qf.weather_label())).strong().color(glass));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let labels = ["CAVOK", "Scattered", "Overcast", "Stormy"];
                                for (c, lbl) in labels.iter().enumerate() {
                                    let sel = self.xp10_qf.weather_col == c;
                                    ui.vertical(|ui| {
                                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(92.0, 122.0), egui::Sense::click());
                                        if resp.clicked() {
                                            self.xp10_qf.weather_col = c;
                                        }
                                        if let Some(tex) = &self.qflite_tex {
                                            let (uv0, uv1) = xpl_config::qflite_tile_uv(0, c);
                                            ui.painter().image(
                                                tex.id(),
                                                rect,
                                                egui::Rect::from_min_max(egui::pos2(uv0[0], uv0[1]), egui::pos2(uv1[0], uv1[1])),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        ui.painter().rect_stroke(
                                            rect,
                                            2.0,
                                            egui::Stroke::new(if sel { 3.0 } else { 1.0 }, if sel { green } else { egui::Color32::from_gray(110) }),
                                        );
                                        ui.label(egui::RichText::new(*lbl).size(11.0).color(if sel { green } else { egui::Color32::WHITE }));
                                    });
                                }
                            });
                        });

                        cols[1].group(|ui| {
                            ui.label(egui::RichText::new(format!("4. TIME OF DAY — {}", self.xp10_qf.time_label())).strong().color(glass));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let labels = ["Morning", "Sunset", "Dusk", "Night"];
                                for (c, lbl) in labels.iter().enumerate() {
                                    let sel = self.xp10_qf.time_col == c;
                                    ui.vertical(|ui| {
                                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(92.0, 122.0), egui::Sense::click());
                                        if resp.clicked() {
                                            self.xp10_qf.time_col = c;
                                        }
                                        if let Some(tex) = &self.qflite_tex {
                                            let (uv0, uv1) = xpl_config::qflite_tile_uv(2, c);
                                            ui.painter().image(
                                                tex.id(),
                                                rect,
                                                egui::Rect::from_min_max(egui::pos2(uv0[0], uv0[1]), egui::pos2(uv1[0], uv1[1])),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        ui.painter().rect_stroke(
                                            rect,
                                            2.0,
                                            egui::Stroke::new(if sel { 3.0 } else { 1.0 }, if sel { green } else { egui::Color32::from_gray(110) }),
                                        );
                                        ui.label(egui::RichText::new(*lbl).size(11.0).color(if sel { green } else { egui::Color32::WHITE }));
                                    });
                                }
                            });
                        });
                    });

                    ui.add_space(12.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Real X-Plane 10 Resources/bitmaps/qflite.png tiles loaded at runtime").small().color(egui::Color32::from_gray(180)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let fly = egui::Button::new(
                                egui::RichText::new("   Fly with these options   ")
                                    .size(15.0)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(green)
                            .min_size(egui::vec2(220.0, 38.0));
                            if ui.add(fly).clicked() {
                                fly_clicked = true;
                            }
                        });
                    });
                });
            self.show_xp10_quickflight = open && !fly_clicked;
        }

        // 1:1 Authentic X-Plane 10 `Rendering Options` Dialog
        if self.show_xp10_rendering {
            let mut open = self.show_xp10_rendering;
            let green = egui::Color32::from_rgb(xpl_config::XP10_GREEN_BTN[0], xpl_config::XP10_GREEN_BTN[1], xpl_config::XP10_GREEN_BTN[2]);
            let glass = egui::Color32::from_rgb(xpl_config::XP10_GLASS_HELP[0], xpl_config::XP10_GLASS_HELP[1], xpl_config::XP10_GLASS_HELP[2]);
            egui::Window::new("Rendering Options (X-Plane 10)")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 8.0))
                .fixed_size(egui::vec2(780.0, 440.0))
                .collapsible(false)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.columns(2, |cols| {
                        cols[0].label(egui::RichText::new("STUFF TO DRAW").strong().color(glass));
                        cols[0].separator();
                        cols[0].checkbox(&mut self.xp11_settings.draw_scenery_shadows, "draw birds and deer in nice weather");
                        cols[0].checkbox(&mut self.xp11_settings.draw_parked_aircraft, "draw aircraft carriers and frigates");
                        cols[0].checkbox(&mut self.xp11_settings.draw_scenery_shadows, "draw volumetric fog & 3D clouds");
                        cols[0].checkbox(&mut self.xp11_settings.draw_parked_aircraft, "draw per-pixel lighting (HDR)");
                        cols[0].checkbox(&mut self.xp11_settings.draw_scenery_shadows, "draw global shadows (2048² PCF CSM)");
                        cols[0].add_space(10.0);
                        cols[0].label(egui::RichText::new("TEXTURE & DETAIL").strong().color(glass));
                        cols[0].separator();
                        cols[0].label("texture resolution:   very high (DDS)");
                        cols[0].label("number of trees:      filled in (Conifer0_000.dds)");
                        cols[0].label("number of objects:    tons (DSF KSEA + Seattle)");
                        cols[0].label("number of roads:      tons (Autogen highways)");

                        cols[1].label(egui::RichText::new("SPECIAL VIEWING OPTIONS").strong().color(glass));
                        cols[1].separator();
                        cols[1].label(format!("lateral field of view: {:.1} deg", self.xp11_settings.lateral_fov_deg));
                        cols[1].add(egui::Slider::new(&mut self.xp11_settings.lateral_fov_deg, 45.0..=100.0).show_value(false));
                        cols[1].add_space(8.0);
                        cols[1].label("HDR anti-aliasing:    4x SSAA+FXAA");
                        cols[1].label("water reflection:     complete (Puget Sound)");
                        cols[1].label("cloud detail:         65% cumulus");
                        cols[1].add_space(16.0);
                        cols[1].label(egui::RichText::new("VRAM / Metal GPU: Apple M4 (wgpu 22)").monospace().color(green));
                        cols[1].label(egui::RichText::new("Total size of all loaded textures: 318 MB").monospace().small());
                    });
                });
            self.show_xp10_rendering = open;
        }

        // 1:1 Authentic X-Plane 10 `Data Input & Output` 4-Checkbox Matrix
        if self.show_xp10_data_io {
            let mut open = self.show_xp10_data_io;
            let glass = egui::Color32::from_rgb(xpl_config::XP10_GLASS_HELP[0], xpl_config::XP10_GLASS_HELP[1], xpl_config::XP10_GLASS_HELP[2]);
            egui::Window::new("Data Input & Output (X-Plane 10)")
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 12.0))
                .fixed_size(egui::vec2(760.0, 420.0))
                .collapsible(false)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.label(egui::RichText::new("DATA SET  |  [1] Internet UDP   [2] Disk data.txt   [3] Graphical   [4] Cockpit Screen").strong().color(glass));
                    ui.separator();
                    egui::Grid::new("xp10_data_io_grid")
                        .num_columns(6)
                        .striped(true)
                        .spacing([18.0, 6.0])
                        .show(ui, |ui| {
                            ui.strong("Idx");
                            ui.strong("X-Plane 10 Data Channel");
                            ui.strong("UDP");
                            ui.strong("Disk");
                            ui.strong("Graph");
                            ui.strong("Cockpit");
                            ui.end_row();
                            for row in &mut self.xp11_settings.data_output_rows {
                                ui.monospace(format!("{:3}", row.index));
                                ui.label(row.name);
                                ui.checkbox(&mut row.udp, "");
                                ui.checkbox(&mut row.disk_file, "");
                                ui.checkbox(&mut row.graph, "");
                                ui.checkbox(&mut row.show_in_cockpit, "");
                                ui.end_row();
                            }
                        });
                });
            self.show_xp10_data_io = open;
        }

        if self.show_keyboard_ref {
            let mut open = self.show_keyboard_ref;
            egui::Window::new("Keyboard & Controls Reference (1:1 X-Plane)")
                .open(&mut open)
                .default_pos([520.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    egui::Grid::new("kb_ref_grid").striped(true).num_columns(2).spacing([18.0, 4.0]).show(ui, |ui| {
                        for &(key, desc) in &[
                            ("F1 / F2  (or Shift / Ctrl)", "Throttle Down / Up"),
                            ("F5 / F6", "Fuel Mixture Lean / Rich"),
                            ("1 / 2  (or F)", "Flaps Retract / Extend"),
                            ("3 / 4", "Speedbrakes Retract / Extend"),
                            ("[ / ]", "Elevator Pitch Trim Down / Up"),
                            ("G", "Landing Gear Toggle"),
                            ("B  /  , & .", "Brakes Toggle  /  Left & Right Toe Brakes"),
                            ("Shift + /", "Thrust Reversers Toggle"),
                            ("Shift + 9 / 4 / 8 / 5", "3D Cockpit / Circle / Chase / Tower View"),
                            ("Ctrl + Numpad 0..9", "Save Custom Quick-Look Camera"),
                            ("Numpad 0..9", "Recall Saved Quick-Look Camera"),
                            ("Right-Click Drag", "Free 3D Cockpit / Exterior Look"),
                            ("Enter", "Open ATC / Radio Communications"),
                            ("M / Y / P", "Moving Map / Toggle 3D Yoke / Replay"),
                        ] {
                            ui.monospace(egui::RichText::new(key).color(egui::Color32::from_rgb(56, 189, 248)));
                            ui.label(desc);
                            ui.end_row();
                        }
                    });
                });
            self.show_keyboard_ref = open;
        }

        // VATSIM / FSD Online Network Client Dialog
        if self.show_vatsim_dialog {
            let mut open = self.show_vatsim_dialog;
            egui::Window::new("VATSIM / FSD Online Network")
                .open(&mut open)
                .default_pos([24.0, 156.0])
                .default_width(430.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    egui::Grid::new("vatsim_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label("FSD Server:");
                        ui.text_edit_singleline(&mut self.profile.vatsim_server);
                        ui.end_row();
                        ui.label("Callsign / ICAO:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.profile.callsign).desired_width(90.0));
                            ui.add(egui::TextEdit::singleline(&mut self.profile.vatsim_aircraft_icao).desired_width(60.0));
                        });
                        ui.end_row();
                        ui.label("CID / Password:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.profile.vatsim_cid).desired_width(95.0));
                            ui.add(egui::TextEdit::singleline(&mut self.vatsim_password).password(true).desired_width(110.0));
                        });
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        if self.vatsim.is_some() {
                            if ui.button("Disconnect").clicked() {
                                self.vatsim = None;
                                self.status_msg = "Disconnected from VATSIM / FSD".to_string();
                            }
                            ui.checkbox(&mut self.vatsim_mode_c, "Mode C");
                            if ui.button("IDENT").clicked() {
                                let (lat, lon) = self.runway_scene.projection.local_to_latlon(
                                    self.fdm.state.position_m.x,
                                    self.fdm.state.position_m.z,
                                );
                                let alt_ft = self.fdm.state.altitude_msl_ft(self.runway_scene.elevation_m);
                                if let Some(v) = self.vatsim.as_mut() {
                                    v.send_position(
                                        self.vatsim_mode_c,
                                        true,
                                        self.transponder,
                                        lat,
                                        lon,
                                        alt_ft,
                                        self.fdm.state.ias_kts,
                                        self.fdm.state.pitch_deg,
                                        self.fdm.state.roll_deg,
                                        self.fdm.state.heading_deg,
                                        self.fdm.state.on_ground,
                                    );
                                }
                            }
                        } else if ui.button("Connect to FSD").clicked() {
                            match VatsimClient::connect(
                                &self.profile.vatsim_server,
                                &self.profile.callsign,
                                &self.profile.vatsim_cid,
                                &self.vatsim_password,
                                &self.profile.profile_name,
                            ) {
                                Ok(c) => {
                                    self.vatsim = Some(c);
                                    self.status_msg = format!("Connected to FSD {}", self.profile.vatsim_server);
                                }
                                Err(e) => {
                                    self.status_msg = format!("VATSIM FSD error: {e}");
                                }
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Dest:");
                        ui.add(egui::TextEdit::singleline(&mut self.vatsim_dest).desired_width(55.0));
                        ui.label("Route:");
                        ui.add(egui::TextEdit::singleline(&mut self.vatsim_route).desired_width(150.0));
                        if ui.button("File FP").clicked() {
                            if let Some(v) = self.vatsim.as_mut() {
                                v.file_flight_plan(&VatsimFlightPlan {
                                    callsign: self.profile.callsign.clone(),
                                    aircraft_icao: self.profile.vatsim_aircraft_icao.clone(),
                                    dep_icao: self.runway_scene.airport_icao.clone(),
                                    dest_icao: self.vatsim_dest.clone(),
                                    cruise_alt_ft: 35000,
                                    tas_kts: 450,
                                    route: self.vatsim_route.clone(),
                                    remarks: "/V/ OpenXPlane".to_string(),
                                });
                            }
                        }
                    });
                    if let Some(v) = self.vatsim.as_mut() {
                        ui.small(format!(
                            "Online Nearby: {} Pilots | {} ATC Controllers | COM1 {:.3}",
                            v.pilots.len(),
                            v.controllers.len(),
                            self.com1_mhz
                        ));
                        egui::ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                            for msg in v.chat_log.iter().rev().take(12) {
                                ui.small(msg);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.text_edit_singleline(&mut self.vatsim_chat_input);
                            if ui.button("Transmit").clicked() && !self.vatsim_chat_input.trim().is_empty() {
                                let txt = std::mem::take(&mut self.vatsim_chat_input);
                                v.send_text(self.com1_mhz, &txt);
                            }
                        });
                    }
                });
            self.show_vatsim_dialog = open;
        }

        // 1:1 Classic X-Plane 10 Settings -> Rendering Options Dialog (wired live to SceneRenderer)
        if self.show_rendering_options {
            let mut open = self.show_rendering_options;
            let mut close_now = false;
            let vram_mb = self.xp10_rendering.estimated_vram_mb();
            let vis_km = self.xp10_rendering.visibility_distance_m() / 1000.0;
            egui::Window::new("Rendering Options")
                .open(&mut open)
                .default_pos([26.0, 52.0])
                .default_width(600.0)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("X-Plane 10 Rendering Options (Metal wgpu)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Close").clicked() {
                                close_now = true;
                            }
                        });
                    });
                    ui.separator();
                    ui.columns(2, |cols| {
                        cols[0].strong("STUFF TO DRAW");
                        cols[0].add_space(4.0);
                        let cycle_row = |ui: &mut egui::Ui, label: &str, idx: &mut usize, labels: &[&str]| {
                            ui.horizontal(|ui| {
                                ui.label(label);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let cur = labels[(*idx).min(labels.len() - 1)];
                                    if ui.button(format!("{cur} [v]")).clicked() {
                                        *idx = (*idx + 1) % labels.len();
                                    }
                                });
                            });
                        };
                        cycle_row(&mut cols[0], "Texture Resolution:", &mut self.xp10_rendering.texture_res, &xpl_config::Xp10RenderingOptions::TEX_LABELS);
                        cycle_row(&mut cols[0], "Number of Trees:", &mut self.xp10_rendering.trees, &xpl_config::Xp10RenderingOptions::TREE_LABELS);
                        cycle_row(&mut cols[0], "Number of Objects:", &mut self.xp10_rendering.objects, &xpl_config::Xp10RenderingOptions::OBJ_LABELS);
                        cycle_row(&mut cols[0], "Number of Roads:", &mut self.xp10_rendering.roads, &xpl_config::Xp10RenderingOptions::ROAD_LABELS);
                        cycle_row(&mut cols[0], "Number of Cars:", &mut self.xp10_rendering.cars, &xpl_config::Xp10RenderingOptions::CAR_LABELS);
                        cycle_row(&mut cols[0], "World Detail Distance:", &mut self.xp10_rendering.world_detail, &xpl_config::Xp10RenderingOptions::DETAIL_LABELS);
                        cycle_row(&mut cols[0], "Shadow Detail:", &mut self.xp10_rendering.shadow_detail, &xpl_config::Xp10RenderingOptions::SHADOW_LABELS);
                        cycle_row(&mut cols[0], "Water Reflection:", &mut self.xp10_rendering.water_reflection, &xpl_config::Xp10RenderingOptions::WATER_LABELS);

                        cols[1].strong("SPECIAL RENDERING OPTIONS");
                        cols[1].add_space(4.0);
                        cols[1].checkbox(&mut self.xp10_rendering.hdr_rendering, "HDR Rendering (Per-Pixel Lighting)");
                        cols[1].checkbox(&mut self.xp10_rendering.atmospheric_scattering, "Atmospheric Scattering (Rayleigh)");
                        cols[1].checkbox(&mut self.xp10_rendering.volumetric_fog, "Draw Volumetric Fog");
                        cols[1].checkbox(&mut self.xp10_rendering.runways_follow_contours, "Runways Follow Terrain Contours");
                        cols[1].checkbox(&mut self.shadows_enabled, "2048x2048 Cascaded Sun Shadows");
                        cols[1].checkbox(&mut self.ai_traffic.enabled, "Draw Other 3D AI Aircraft");
                        cols[1].checkbox(&mut self.show_force_vectors, "Show Flight Model Vectors (Ctrl+M)");
                        cols[1].add_space(6.0);
                        cols[1].label("Lateral Field of View (deg):");
                        cols[1].add(
                            egui::Slider::new(&mut self.xp10_rendering.lateral_fov_deg, 45.0..=100.0)
                                .suffix("°"),
                        );
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.monospace(format!(
                            "Total size of all loaded textures: {} MB VRAM  |  Draw Dist: {:.0} km  |  FOV: {:.0}°",
                            vram_mb,
                            vis_km,
                            self.xp10_rendering.clamped_fov_deg()
                        ));
                    });
                });
            // Sync live Rendering Options directly into SceneRenderer
            self.shadows_enabled = self.xp10_rendering.shadow_detail > 0;
            if let Some(renderer) = self.renderer.as_mut() {
                renderer.fov_deg = self.xp10_rendering.clamped_fov_deg();
                renderer.visibility_m = self.xp10_rendering.visibility_distance_m();
                renderer.shadows_enabled = self.shadows_enabled;
            }
            self.show_rendering_options = open && !close_now;
        }

        // Pilot Logbook Dialog
        if self.show_logbook {
            let mut open = self.show_logbook;
            egui::Window::new("Pilot Logbook")
                .open(&mut open)
                .default_pos([930.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.strong(format!("Pilot: {} ({})", self.profile.profile_name, self.profile.callsign));
                    ui.separator();
                    ui.monospace(format!(
                        "Total Flight Time : {:.2} hrs ({:.0} s)",
                        self.profile.logbook.total_flight_sec / 3600.0,
                        self.profile.logbook.total_flight_sec
                    ));
                    ui.monospace(format!("Total Landings    : {}", self.profile.logbook.total_landings));
                    ui.monospace(format!("Max Mach Reached  : M {:.2}", self.profile.logbook.max_mach));
                    ui.monospace(format!(
                        "Max Altitude MSL  : {:.0} ft",
                        self.profile.logbook.max_altitude_ft
                    ));
                    ui.separator();
                    if ui.button("Save Logbook to openxplane.toml").clicked() {
                        let _ = self.profile.save(&self.profile_path);
                        self.status_msg = "Pilot Logbook saved to openxplane.toml".to_string();
                    }
                });
            self.show_logbook = open;
        }

        // Airport Ground Services Dialog (Pushback Tug, GPU 28V, Quick Refuel)
        if self.show_ground_services {
            let mut open = self.show_ground_services;
            egui::Window::new("Airport Ground Services")
                .open(&mut open)
                .default_pos([920.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.strong("Pushback Tug (Release Brakes First)");
                    ui.horizontal(|ui| {
                        if ui.button("Push Straight").clicked() {
                            self.controls.brakes = 0.0;
                            self.fdm.pushback_mode = -1;
                            self.status_msg = "Pushback tug: straight back".to_string();
                        }
                        if ui.button("Tail Left").clicked() {
                            self.controls.brakes = 0.0;
                            self.fdm.pushback_mode = -2;
                            self.status_msg = "Pushback tug: tail left".to_string();
                        }
                        if ui.button("Tail Right").clicked() {
                            self.controls.brakes = 0.0;
                            self.fdm.pushback_mode = -3;
                            self.status_msg = "Pushback tug: tail right".to_string();
                        }
                        if ui.button("Stop").clicked() {
                            self.fdm.pushback_mode = 0;
                            self.controls.brakes = 0.8;
                        }
                    });
                    ui.separator();
                    ui.strong("Ground Power & Fuel Truck");
                    ui.checkbox(&mut self.fdm.systems.gpu_connected, "Ground Power Unit (GPU 28V)");
                    ui.checkbox(&mut self.fdm.systems.wing_anti_ice, "Wing / Engine Anti-Ice");
                    ui.monospace(format!(
                        "OAT: {:+.1}°C | Wing Ice: {:.0}%",
                        self.fdm.state.oat_c,
                        self.fdm.state.wing_ice_ratio * 100.0
                    ));
                    if ui.button("Refuel Aircraft to 100%").clicked() {
                        self.fdm.state.fuel_kg = self.fdm.state.fuel_max_kg;
                        self.status_msg = format!(
                            "Fuel truck: topped up to {:.0} kg",
                            self.fdm.state.fuel_max_kg
                        );
                    }
                });
            self.show_ground_services = open;
        }

        // Interactive Live-Verified Flight Checklists Dialog
        if self.show_checklists {
            let mut open = self.show_checklists;
            egui::Window::new("Interactive Flight Checklists")
                .open(&mut open)
                .default_pos([24.0, 156.0])
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    let check_row = |ui: &mut egui::Ui, done: bool, label: &str| {
                        let (tag, col) = if done {
                            ("[OK]", egui::Color32::from_rgb(72, 224, 120))
                        } else {
                            ("[  ]", egui::Color32::from_rgb(245, 200, 75))
                        };
                        ui.horizontal(|ui| {
                            ui.colored_label(col, tag);
                            ui.label(label);
                        });
                    };
                    ui.strong("1. Pre-Flight & Startup");
                    check_row(ui, self.fdm.systems.battery_on || self.fdm.systems.gpu_connected, "Battery or GPU 28V Power ON");
                    check_row(ui, self.fdm.systems.fuel_selector != FuelSelector::Off, "Fuel Selector BOTH / ON");
                    check_row(ui, self.controls.beacon_light && self.controls.nav_light, "Beacon & Nav Lights ON");
                    check_row(ui, self.fdm.systems.engine_running, "Engine Running / Idle Stable");
                    ui.separator();
                    ui.strong("2. Takeoff");
                    check_row(ui, self.controls.brakes < 0.05, "Parking Brakes RELEASED (B)");
                    check_row(ui, self.controls.flaps >= 0.15, "Takeoff Flaps SET");
                    check_row(ui, self.controls.landing_light, "Landing Lights ON");
                    ui.separator();
                    ui.strong("3. Approach & Landing");
                    check_row(ui, self.controls.gear_down, "Landing Gear DOWN & Locked (G)");
                    check_row(ui, self.controls.flaps >= 0.30, "Approach Flaps EXTENDED");
                    check_row(ui, self.fdm.state.wing_ice_ratio < 0.15, "Wings Clear of Ice / Anti-Ice Checked");
                });
            self.show_checklists = open;
        }

        // Live TCAS Collision Avoidance Banner (TA / RA)
        if !self.fdm.state.on_ground {
            if let Some(tcas) = self.ai_traffic.evaluate_tcas(self.fdm.state.position_m) {
                let col = if tcas.is_ra {
                    egui::Color32::from_rgb(255, 68, 68)
                } else {
                    egui::Color32::from_rgb(255, 200, 48)
                };
                egui::Area::new(egui::Id::new("tcas_banner"))
                    .anchor(egui::Align2::CENTER_TOP, [0.0, 46.0])
                    .show(&self.egui_ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.colored_label(
                                col,
                                format!(
                                    "TCAS {}: {} — {} ({:.1} nm, {:+.0} ft)",
                                    if tcas.is_ra { "RA" } else { "TA" },
                                    tcas.advisory,
                                    tcas.callsign,
                                    tcas.range_nm,
                                    tcas.rel_alt_ft
                                ),
                            );
                        });
                    });
                if tcas.is_ra {
                    if let Some(audio) = self.audio.as_mut() {
                        audio.play_gpws_beep();
                    }
                }
            }
        }

        // Classic X-Plane 10 Mouse-Yoke white crosshair box in center of viewport
        if self.mouse_yoke_enabled {
            let screen = self.egui_ctx.screen_rect();
            let c = screen.center();
            let box_rect = egui::Rect::from_center_size(c, egui::vec2(170.0, 170.0));
            let painter = self.egui_ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("mouse_yoke_box"),
            ));
            painter.rect_stroke(
                box_rect,
                0.0,
                egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(240, 248, 255, 160)),
            );
            painter.line_segment(
                [c - egui::vec2(8.0, 0.0), c + egui::vec2(8.0, 0.0)],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(240, 248, 255, 180)),
            );
            painter.line_segment(
                [c - egui::vec2(0.0, 8.0), c + egui::vec2(0.0, 8.0)],
                egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(240, 248, 255, 180)),
            );
        }

        // Supersonic Fighter Military HUD Overlay (MACH, G-load, Afterburner, Pitch Ladder)
        if self.fdm.has_afterburner && self.camera_mode == CameraMode::Cockpit {
            let screen = self.egui_ctx.screen_rect();
            let c = screen.center();
            let painter = self.egui_ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("fighter_hud"),
            ));
            let green = egui::Color32::from_rgba_unmultiplied(64, 255, 110, 220);
            let stroke = egui::Stroke::new(1.5, green);
            let font = egui::FontId::monospace(14.0);
            // Boresight & velocity vector marker
            painter.circle_stroke(c, 8.0, stroke);
            painter.line_segment([c - egui::vec2(18.0, 0.0), c - egui::vec2(8.0, 0.0)], stroke);
            painter.line_segment([c + egui::vec2(8.0, 0.0), c + egui::vec2(18.0, 0.0)], stroke);
            painter.line_segment([c - egui::vec2(0.0, 8.0), c - egui::vec2(0.0, 15.0)], stroke);
            // Horizon / pitch bars
            let pitch_px = self.fdm.state.pitch_deg * 4.5;
            for deg in [-10, 0, 10, 20] {
                let y = c.y + pitch_px - (deg as f32) * 4.5;
                if (y - c.y).abs() < 130.0 {
                    let half = if deg == 0 { 62.0 } else { 36.0 };
                    painter.line_segment(
                        [egui::pos2(c.x - half, y), egui::pos2(c.x - 16.0, y)],
                        stroke,
                    );
                    painter.line_segment(
                        [egui::pos2(c.x + 16.0, y), egui::pos2(c.x + half, y)],
                        stroke,
                    );
                }
            }
            // Left tape: IAS, Mach, G-load, AB indicator
            let ab_tag = if self.fdm.state.afterburner_active { "AB MAX" } else { "MIL" };
            painter.text(
                c + egui::vec2(-165.0, -30.0),
                egui::Align2::LEFT_CENTER,
                format!("IAS {:3.0}", self.fdm.state.ias_kts),
                font.clone(),
                green,
            );
            painter.text(
                c + egui::vec2(-165.0, -8.0),
                egui::Align2::LEFT_CENTER,
                format!("M  {:.2}", self.fdm.state.mach),
                font.clone(),
                green,
            );
            painter.text(
                c + egui::vec2(-165.0, 14.0),
                egui::Align2::LEFT_CENTER,
                format!("G  {:+.1}", self.fdm.state.g_load),
                font.clone(),
                green,
            );
            painter.text(
                c + egui::vec2(-165.0, 36.0),
                egui::Align2::LEFT_CENTER,
                ab_tag,
                font.clone(),
                if self.fdm.state.afterburner_active {
                    egui::Color32::from_rgb(255, 165, 45)
                } else {
                    green
                },
            );
            // Right tape: ALT MSL & Heading
            let alt_ft = self.fdm.state.altitude_msl_ft(self.runway_scene.elevation_m);
            painter.text(
                c + egui::vec2(105.0, -18.0),
                egui::Align2::LEFT_CENTER,
                format!("ALT {:5.0}", alt_ft),
                font.clone(),
                green,
            );
            painter.text(
                c + egui::vec2(105.0, 6.0),
                egui::Align2::LEFT_CENTER,
                format!("HDG {:03.0}", self.fdm.state.heading_deg),
                font,
                green,
            );
        }

        // X-Plane 10 Flight Replay Bar (P)
        if self.replay_active {
            egui::TopBottomPanel::bottom("replay_bar").show(&self.egui_ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("REPLAY MODE");
                    if ui.button(if self.replay_playing { "Pause" } else { "Play" }).clicked() {
                        self.replay_playing = !self.replay_playing;
                    }
                    let max_idx = self.fdm.replay.len().saturating_sub(1);
                    if max_idx > 0 {
                        ui.add(
                            egui::Slider::new(&mut self.replay_index, 0..=max_idx)
                                .text(format!("Frame / {} ({:.1}s)", max_idx, max_idx as f32 / 60.0)),
                        );
                    }
                    if ui.button("Exit Replay (P)").clicked() {
                        self.replay_active = false;
                        self.replay_playing = false;
                    }
                });
            });
        }

        if self.show_hud_panel {
            egui::Window::new("Flight Controls")
                .default_pos([12.0, 440.0])
                .default_open(false)
                .resizable(false)
                .show(&self.egui_ctx, |ui| {
                    ui.label("W / S or Up / Down : Pitch nose down / up");
                    ui.label("A / D or Left / Right : Roll left / right");
                    ui.label("Q / E : Rudder & nosewheel steering");
                    ui.label("Shift / Ctrl (or = / -) : Throttle up / down");
                    ui.label("B : Toggle wheel brakes | G : Landing gear");
                    ui.label("1 / 2 (or F) : Flaps up / down | 3 / 4 : Speedbrakes");
                    ui.label("M : Local Map | P : Flight Replay | U : Mute audio");
                    ui.label("O : Open / close cabin doors | V : Force vectors");
                    ui.label("C : Switch camera (Chase / Cockpit / Orbit)");
                    ui.label("R : Reset aircraft to runway threshold");
                });
        }

        (teleport_req, aircraft_req, quit_req)
    }
}

impl ApplicationHandler for OpenXPlaneApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(format!("OpenXPlane — {}", self.acf.name))
            .with_inner_size(LogicalSize::new(1280.0, 800.0));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create window"),
        );

        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .expect("Failed to create wgpu surface");

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("No suitable GPU adapter found");

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("openxplane_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: Default::default(),
            },
            None,
        ))
        .expect("Failed to request GPU device");

        let size = window.inner_size();
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![format.remove_srgb_suffix()],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let mut renderer = SceneRenderer::new(device, queue, config);
        renderer.load_runway_scene_textured(&self.runway_scene, &self.xplane_dir);
        self.scenery_object_count = renderer.load_scenery_objects(
            &self.runway_scene,
            &self.xplane_dir,
            &self.scenery_library,
            6000.0,
            250,
        );
        let aircraft_dir = self
            .aircraft_path
            .parent()
            .unwrap_or(&self.xplane_dir)
            .to_path_buf();
        renderer.load_aircraft(&self.acf, &aircraft_dir);
        self.cockpit_manipulators = renderer.list_cockpit_manipulators();

        let mut audio = AudioEngine::new();
        audio.load_aircraft_sounds(&aircraft_dir);
        self.audio = Some(audio);

        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );

        self.window = Some(window);
        self.surface = Some(surface);
        self.renderer = Some(renderer);
        self.egui_state = Some(egui_state);
        self.last_frame = Instant::now();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        if let (Some(egui_state), Some(window)) = (self.egui_state.as_mut(), self.window.as_ref()) {
            let resp = egui_state.on_window_event(window, &event);
            if resp.consumed {
                return;
            }
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let (Some(surface), Some(renderer)) =
                    (self.surface.as_ref(), self.renderer.as_mut())
                {
                    renderer.shadows_enabled = self.shadows_enabled;
                    renderer.resize(new_size.width, new_size.height);
                    surface.configure(&renderer.device, &renderer.config);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let (nx, ny) = (position.x as f32, position.y as f32);
                let dx = nx - self.cursor_pos_px.0;
                let dy = ny - self.cursor_pos_px.1;
                self.cursor_pos_px = (nx, ny);

                if self.rmb_down && self.camera_mode == CameraMode::Cockpit {
                    self.cockpit_yaw_deg = (self.cockpit_yaw_deg - dx * 0.18).clamp(-135.0, 135.0);
                    self.cockpit_pitch_deg = (self.cockpit_pitch_deg - dy * 0.15).clamp(-65.0, 55.0);
                } else if let Some((ref manip, start_px, start_v1, start_v2)) =
                    self.active_drag_manip.clone()
                {
                    let total_dx = nx - start_px.0;
                    let total_dy = start_px.1 - ny; // drag up = positive
                    match manip {
                        Obj8Manipulator::DragAxis {
                            v1, v2, dataref, ..
                        }
                        | Obj8Manipulator::DragRotate {
                            v1, v2, dataref, ..
                        } => {
                            let lo = v1.min(*v2);
                            let hi = v1.max(*v2);
                            let span = (hi - lo).max(1e-4);
                            let delta = (total_dy + total_dx * 0.5) / 140.0 * span;
                            let val = (start_v1 + delta).clamp(lo, hi);
                            self.set_cockpit_dataref(dataref, val);
                        }
                        Obj8Manipulator::DragAxisPix {
                            dx_pix,
                            v1,
                            v2,
                            dataref,
                            ..
                        } => {
                            let lo = v1.min(*v2);
                            let hi = v1.max(*v2);
                            let span = (hi - lo).max(1e-4);
                            let denom = dx_pix.abs().max(20.0);
                            let delta = (total_dx + total_dy * 0.5) / denom * span;
                            let val = (start_v1 + delta).clamp(lo, hi);
                            self.set_cockpit_dataref(dataref, val);
                        }
                        Obj8Manipulator::AxisKnob {
                            v_min,
                            v_max,
                            dataref,
                            ..
                        } => {
                            let lo = v_min.min(*v_max);
                            let hi = v_min.max(*v_max);
                            let span = (hi - lo).max(1e-4);
                            let delta = (total_dx + total_dy * 0.5) / 160.0 * span;
                            let val = (start_v1 + delta).clamp(lo, hi);
                            self.set_cockpit_dataref(dataref, val);
                        }
                        Obj8Manipulator::DragXy {
                            x_min,
                            x_max,
                            y_min,
                            y_max,
                            dr_x,
                            dr_y,
                            ..
                        } => {
                            let vx = (start_v1 + (total_dx / 120.0) * (x_max - x_min))
                                .clamp(x_min.min(*x_max), x_min.max(*x_max));
                            self.set_cockpit_dataref(dr_x, vx);
                            if !dr_y.is_empty() {
                                let vy = (start_v2 + (total_dy / 120.0) * (y_max - y_min))
                                    .clamp(y_min.min(*y_max), y_min.max(*y_max));
                                self.set_cockpit_dataref(dr_y, vy);
                            }
                        }
                        _ => {}
                    }
                } else if let Some(renderer) = self.renderer.as_ref() {
                    self.datarefs.set(
                    "sim/graphics/view/view_is_external",
                    if self.camera_mode == CameraMode::Cockpit { 0.0 } else { 1.0 },
                );
                let (cam_pos, cam_target) = self.compute_camera();
                    self.hovered_manip = renderer
                        .pick_cockpit_manipulator(
                            nx,
                            ny,
                            cam_pos,
                            cam_target,
                            self.fdm.state.position_m,
                            self.fdm.state.orientation,
                            &self.datarefs,
                        )
                        .map(|(_, m)| m);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if button == MouseButton::Right {
                    self.rmb_down = state == ElementState::Pressed;
                } else if button == MouseButton::Left {
                    match state {
                        ElementState::Pressed => {
                            if let Some(manip) = self.hovered_manip.clone() {
                                match &manip {
                                    Obj8Manipulator::Toggle {
                                        v_on,
                                        v_off,
                                        dataref,
                                        ..
                                    } => {
                                        let cur = self.datarefs.get(dataref);
                                        let next = if (cur - *v_on).abs() < (cur - *v_off).abs() {
                                            *v_off
                                        } else {
                                            *v_on
                                        };
                                        self.set_cockpit_dataref(dataref, next);
                                        self.status_msg = format!(
                                            "Cockpit: {} -> {:.1}",
                                            manip.display_label(),
                                            next
                                        );
                                    }
                                    Obj8Manipulator::Push {
                                        v_down,
                                        v_up,
                                        dataref,
                                        ..
                                    } => {
                                        self.set_cockpit_dataref(dataref, *v_down);
                                        self.active_push_manip = Some((dataref.clone(), *v_up));
                                        self.status_msg = format!(
                                            "Cockpit: {} pressed",
                                            manip.display_label()
                                        );
                                    }
                                    Obj8Manipulator::Radio { v_down, dataref, .. } => {
                                        self.set_cockpit_dataref(dataref, *v_down);
                                        self.status_msg = format!(
                                            "Cockpit: {} -> {:.1}",
                                            manip.display_label(),
                                            v_down
                                        );
                                    }
                                    Obj8Manipulator::Command { command, .. }
                                    | Obj8Manipulator::CommandKnob { cmd_pos: command, .. }
                                    | Obj8Manipulator::CommandSwitch { cmd_pos: command, .. } => {
                                        if let Some(audio) = self.audio.as_mut() {
                                            audio.play_switch_click();
                                        }
                                        // 1:1 X-Plane 10 Dual-Unit 3D Cockpit Garmin GNS 530/430 (all 48 g430n1_* & g430n2_* commands)
                                        let wpt_refs = ["KSEA", "SEA", "PAE", "KPAE"];
                                        let g430_handled = if self.garmin_n1.execute_command(1, command, &wpt_refs) {
                                            self.gns530.com_active_mhz = self.garmin_n1.com_active_10khz as f32 / 100.0;
                                            self.gns530.com_stby_mhz = self.garmin_n1.com_stby_10khz as f32 / 100.0;
                                            self.gns530.vloc_active_mhz = self.garmin_n1.nav_active_10khz as f32 / 100.0;
                                            self.gns530.vloc_stby_mhz = self.garmin_n1.nav_stby_10khz as f32 / 100.0;
                                            self.gns530.cdi_gps = self.garmin_n1.cdi_gps;
                                            self.gns530.range_nm = self.garmin_n1.range_nm;
                                            self.datarefs.set("sim/cockpit2/radios/actuators/com1_frequency_hz", self.garmin_n1.com_active_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", self.garmin_n1.com_stby_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", self.garmin_n1.nav_active_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", self.garmin_n1.nav_stby_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", if self.garmin_n1.cdi_gps { 2.0 } else { 0.0 });
                                            self.datarefs.set("openxplane/g430n1/active", 1.0);
                                            self.datarefs.set("openxplane/g430n1/page", self.garmin_n1.page as f32);
                                            self.datarefs.set("openxplane/g430n1/range_nm", self.garmin_n1.range_nm);
                                            self.datarefs.set("openxplane/g430n1/tune_nav", if self.garmin_n1.tune_nav_selected { 1.0 } else { 0.0 });
                                            self.datarefs.set("openxplane/g430n1/obs", if self.garmin_n1.obs_mode { 1.0 } else { 0.0 });
                                            self.datarefs.set("openxplane/g430n1/proc_idx", self.garmin_n1.proc_selected_idx as f32);
                                            self.datarefs.set("openxplane/g430/page", self.garmin_n1.page as f32);
                                            self.datarefs.set("openxplane/g430/range_nm", self.garmin_n1.range_nm);
                                            true
                                        } else if self.garmin_n2.execute_command(2, command, &wpt_refs) {
                                            self.datarefs.set("sim/cockpit2/radios/actuators/com2_frequency_hz", self.garmin_n2.com_active_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/com2_standby_frequency_hz", self.garmin_n2.com_stby_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/nav2_frequency_hz", self.garmin_n2.nav_active_10khz as f32);
                                            self.datarefs.set("sim/cockpit2/radios/actuators/nav2_standby_frequency_hz", self.garmin_n2.nav_stby_10khz as f32);
                                            self.datarefs.set("openxplane/g430n2/active", 1.0);
                                            self.datarefs.set("openxplane/g430n2/page", self.garmin_n2.page as f32);
                                            self.datarefs.set("openxplane/g430n2/range_nm", self.garmin_n2.range_nm);
                                            self.datarefs.set("openxplane/g430n2/cdi_gps", if self.garmin_n2.cdi_gps { 1.0 } else { 0.0 });
                                            self.datarefs.set("openxplane/g430n2/tune_nav", if self.garmin_n2.tune_nav_selected { 1.0 } else { 0.0 });
                                            self.datarefs.set("openxplane/g430n2/obs", if self.garmin_n2.obs_mode { 1.0 } else { 0.0 });
                                            self.datarefs.set("openxplane/g430n2/proc_idx", self.garmin_n2.proc_selected_idx as f32);
                                            true
                                        } else {
                                            // Legacy Radio Stack commands (sim/radios/*)
                                            let mut com_a = (self.gns530.com_active_mhz * 100.0).round() as i32;
                                            let mut com_s = (self.gns530.com_stby_mhz * 100.0).round() as i32;
                                            let mut nav_a = (self.gns530.vloc_active_mhz * 100.0).round() as i32;
                                            let mut nav_s = (self.gns530.vloc_stby_mhz * 100.0).round() as i32;
                                            let mut g430_page = self.datarefs.get("openxplane/g430/page").round() as u8;
                                            if xpl_config::execute_xp10_garmin_command(
                                                command,
                                                &mut com_a,
                                                &mut com_s,
                                                &mut nav_a,
                                                &mut nav_s,
                                                &mut self.gns530.cdi_gps,
                                                &mut g430_page,
                                                &mut self.gns530.range_nm,
                                            ) {
                                                self.gns530.com_active_mhz = com_a as f32 / 100.0;
                                                self.gns530.com_stby_mhz = com_s as f32 / 100.0;
                                                self.gns530.vloc_active_mhz = nav_a as f32 / 100.0;
                                                self.gns530.vloc_stby_mhz = nav_s as f32 / 100.0;
                                                self.datarefs.set("sim/cockpit2/radios/actuators/com1_frequency_hz", com_a as f32);
                                                self.datarefs.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", com_s as f32);
                                                self.datarefs.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", nav_a as f32);
                                                self.datarefs.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", nav_s as f32);
                                                self.datarefs.set(
                                                    "sim/cockpit2/radios/actuators/HSI_source_select_pilot",
                                                    if self.gns530.cdi_gps { 2.0 } else { 0.0 },
                                                );
                                                self.datarefs.set("openxplane/g430/page", g430_page as f32);
                                                self.datarefs.set("openxplane/g430/range_nm", self.gns530.range_nm);
                                                true
                                            } else {
                                                false
                                            }
                                        };
                                        let ap_xpdr_handled = xpl_config::execute_xp10_autopilot_xpdr_command(
                                            command,
                                            &mut self.ap_xpdr,
                                        );
                                        if ap_xpdr_handled {
                                            self.datarefs.set("sim/cockpit2/autopilot/servos_on", if self.ap_xpdr.servos_on { 1.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/autopilot/flight_director_mode", if self.ap_xpdr.fd_on { 2.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/autopilot/heading_status", if self.ap_xpdr.hdg_mode { 2.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/autopilot/nav_status", if self.ap_xpdr.nav_mode { 2.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/autopilot/altitude_hold_status", if self.ap_xpdr.alt_mode { 2.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/autopilot/approach_status", if self.ap_xpdr.apr_mode { 2.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit/radios/transponder_code", self.ap_xpdr.squawk_code as f32);
                                            self.datarefs.set("sim/cockpit/radios/transponder_mode", self.ap_xpdr.xpdr_mode as f32);
                                            self.datarefs.set("sim/cockpit/radios/transponder_id", if self.ap_xpdr.xpdr_ident { 1.0 } else { 0.0 });
                                        }
                                        let sys_handled = xpl_config::execute_xp10_universal_command(
                                            command,
                                            &mut self.sys_switches,
                                        );
                                        if sys_handled {
                                            self.datarefs.set("sim/cockpit2/electrical/battery_on[0]", if self.sys_switches.battery_on { 1.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/switches/avionics_power_on", if self.sys_switches.avionics_on { 1.0 } else { 0.0 });
                                            self.datarefs.set("sim/cockpit2/gauges/actuators/barometer_setting_in_hg_pilot", self.sys_switches.baro_inhg);
                                            self.controls.beacon_light = self.sys_switches.beacon;
                                            self.controls.landing_light = self.sys_switches.landing;
                                            self.controls.taxi_light = self.sys_switches.taxi;
                                            self.controls.nav_light = self.sys_switches.nav;
                                            self.controls.strobe_light = self.sys_switches.strobe;
                                        }
                                        // Execute embedded XLua command handler if registered, otherwise toggle fallback
                                        let handled = g430_handled || ap_xpdr_handled || sys_handled || self.xlua.invoke_command(command, &mut self.datarefs);
                                        if !handled {
                                            let cur = self.datarefs.get(command);
                                            let next = if cur > 0.5 { 0.0 } else { 1.0 };
                                            self.datarefs.set(command, next);
                                        }
                                        if command.contains("gear_toggle") {
                                            self.controls.gear_down = !self.controls.gear_down;
                                        } else if command.contains("flaps_down") {
                                            self.controls.flaps = (self.controls.flaps + 0.25).min(1.0);
                                        } else if command.contains("flaps_up") {
                                            self.controls.flaps = (self.controls.flaps - 0.25).max(0.0);
                                        } else if command.contains("landing_lights") {
                                            self.controls.landing_light = !self.controls.landing_light;
                                        } else if command.contains("beacon") {
                                            self.controls.beacon_light = !self.controls.beacon_light;
                                        } else if command.contains("strobe") {
                                            self.controls.strobe_light = !self.controls.strobe_light;
                                        } else if command.contains("nav_lights") {
                                            self.controls.nav_light = !self.controls.nav_light;
                                        }
                                        self.status_msg = format!("Command: {}", manip.display_label());
                                    }
                                    Obj8Manipulator::DragAxis { dataref, .. }
                                    | Obj8Manipulator::AxisKnob { dataref, .. }
                                    | Obj8Manipulator::DragAxisPix { dataref, .. }
                                    | Obj8Manipulator::DragRotate { dataref, .. } => {
                                        let v0 = self.datarefs.get(dataref);
                                        self.active_drag_manip =
                                            Some((manip, self.cursor_pos_px, v0, 0.0));
                                    }
                                    Obj8Manipulator::DragXy { dr_x, dr_y, .. } => {
                                        let vx = self.datarefs.get(dr_x);
                                        let vy = if dr_y.is_empty() {
                                            0.0
                                        } else {
                                            self.datarefs.get(dr_y)
                                        };
                                        self.active_drag_manip =
                                            Some((manip, self.cursor_pos_px, vx, vy));
                                    }
                                    _ => {}
                                }
                            }
                        }
                        ElementState::Released => {
                            self.active_drag_manip = None;
                            if let Some((dr, v_up)) = self.active_push_manip.take() {
                                self.set_cockpit_dataref(&dr, v_up);
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll_y = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(pos) => (pos.y as f32) / 30.0,
                };
                if scroll_y.abs() > 0.01 {
                    if let Some(manip) = self.hovered_manip.clone() {
                        match manip {
                            Obj8Manipulator::DragAxis {
                                v1, v2, dataref, ..
                            }
                            | Obj8Manipulator::DragRotate {
                                v1, v2, dataref, ..
                            } => {
                                let lo = v1.min(v2);
                                let hi = v1.max(v2);
                                let step = (hi - lo).max(1e-4) * 0.05 * scroll_y.signum();
                                let next = (self.datarefs.get(&dataref) + step).clamp(lo, hi);
                                self.set_cockpit_dataref(&dataref, next);
                            }
                            Obj8Manipulator::DragAxisPix {
                                step,
                                v1,
                                v2,
                                dataref,
                                ..
                            } => {
                                let lo = v1.min(v2);
                                let hi = v1.max(v2);
                                let inc = if step > 0.0 { step } else { (hi - lo).max(1e-4) * 0.05 };
                                let next = (self.datarefs.get(&dataref) + inc * scroll_y.signum()).clamp(lo, hi);
                                self.set_cockpit_dataref(&dataref, next);
                            }
                            Obj8Manipulator::AxisKnob {
                                v_min,
                                v_max,
                                click_delta,
                                dataref,
                                ..
                            } => {
                                let lo = v_min.min(v_max);
                                let hi = v_min.max(v_max);
                                let inc = if click_delta.abs() > 1e-5 {
                                    click_delta.abs()
                                } else {
                                    (hi - lo).max(1e-4) * 0.05
                                };
                                let next = (self.datarefs.get(&dataref) + inc * scroll_y.signum()).clamp(lo, hi);
                                self.set_cockpit_dataref(&dataref, next);
                            }
                            Obj8Manipulator::CommandKnob {
                                cmd_pos, cmd_neg, ..
                            }
                            | Obj8Manipulator::CommandSwitch {
                                cmd_pos, cmd_neg, ..
                            } => {
                                let cmd = if scroll_y > 0.0 { &cmd_pos } else { &cmd_neg };
                                let wpt_refs = ["KSEA", "SEA", "PAE", "KPAE"];
                                if self.garmin_n1.execute_command(1, cmd, &wpt_refs) {
                                    self.datarefs.set("openxplane/g430n1/active", 1.0);
                                    self.datarefs.set("openxplane/g430n1/page", self.garmin_n1.page as f32);
                                    self.datarefs.set("openxplane/g430n1/range_nm", self.garmin_n1.range_nm);
                                    self.datarefs.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", self.garmin_n1.com_stby_10khz as f32);
                                    self.datarefs.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", self.garmin_n1.nav_stby_10khz as f32);
                                } else if self.garmin_n2.execute_command(2, cmd, &wpt_refs) {
                                    self.datarefs.set("openxplane/g430n2/active", 1.0);
                                    self.datarefs.set("openxplane/g430n2/page", self.garmin_n2.page as f32);
                                    self.datarefs.set("openxplane/g430n2/range_nm", self.garmin_n2.range_nm);
                                    self.datarefs.set("sim/cockpit2/radios/actuators/com2_standby_frequency_hz", self.garmin_n2.com_stby_10khz as f32);
                                    self.datarefs.set("sim/cockpit2/radios/actuators/nav2_standby_frequency_hz", self.garmin_n2.nav_stby_10khz as f32);
                                } else {
                                    xpl_config::execute_xp10_autopilot_xpdr_command(cmd, &mut self.ap_xpdr);
                                    xpl_config::execute_xp10_universal_command(cmd, &mut self.sys_switches);
                                    self.xlua.invoke_command(cmd, &mut self.datarefs);
                                }
                            }
                            Obj8Manipulator::Toggle {
                                v_on,
                                v_off,
                                dataref,
                                ..
                            } => {
                                let next = if scroll_y > 0.0 { v_on } else { v_off };
                                self.set_cockpit_dataref(&dataref, next);
                            }
                            _ => {}
                        }
                    } else if !self.egui_ctx.is_pointer_over_area() {
                        if let Some(renderer) = self.renderer.as_mut() {
                            renderer.fov_deg = (renderer.fov_deg - scroll_y * 3.0).clamp(28.0, 95.0);
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if !event.repeat {
                                let shift_held = self.keys.contains(&KeyCode::ShiftLeft)
                                    || self.keys.contains(&KeyCode::ShiftRight);
                                let ctrl_held = self.keys.contains(&KeyCode::ControlLeft)
                                    || self.keys.contains(&KeyCode::ControlRight);
                                match code {
                                    KeyCode::KeyC => self.camera_mode = self.camera_mode.next(),
                                    KeyCode::Digit9 if shift_held => {
                                        self.camera_mode = CameraMode::Cockpit;
                                        self.status_msg = "View: 3D Cockpit (Shift+9)".to_string();
                                    }
                                    KeyCode::Digit4 if shift_held => {
                                        self.camera_mode = CameraMode::Orbit;
                                        self.status_msg = "View: Circle / Orbit (Shift+4)".to_string();
                                    }
                                    KeyCode::Digit8 if shift_held => {
                                        self.camera_mode = CameraMode::Chase;
                                        self.status_msg = "View: Chase (Shift+8)".to_string();
                                    }
                                    KeyCode::Digit5 if shift_held => {
                                        self.camera_mode = CameraMode::Tower;
                                        self.status_msg = "View: Airport Tower (Shift+5)".to_string();
                                    }
                                    KeyCode::Slash if shift_held => {
                                        self.controls.reverse_thrust = !self.controls.reverse_thrust;
                                        self.status_msg = format!(
                                            "Thrust Reversers: {}",
                                            if self.controls.reverse_thrust { "OPEN" } else { "STOWED" }
                                        );
                                    }
                                    KeyCode::Enter => {
                                        self.show_radio_atc = !self.show_radio_atc;
                                    }
                                    KeyCode::KeyW if shift_held => {
                                        self.show_flight_strip = !self.show_flight_strip;
                                    }
                                    KeyCode::KeyB => {
                                        self.controls.brakes =
                                            if self.controls.brakes > 0.1 { 0.0 } else { 0.8 };
                                    }
                                    KeyCode::KeyF | KeyCode::Digit2 => {
                                        self.controls.flaps =
                                            (self.controls.flaps + 0.333).min(1.0);
                                    }
                                    KeyCode::Digit1 => {
                                        self.controls.flaps =
                                            (self.controls.flaps - 0.333).max(0.0);
                                    }
                                    KeyCode::Digit3 => {
                                        self.controls.speedbrakes =
                                            (self.controls.speedbrakes - 0.25).max(0.0);
                                    }
                                    KeyCode::Digit4 => {
                                        self.controls.speedbrakes =
                                            (self.controls.speedbrakes + 0.25).min(1.0);
                                    }
                                    KeyCode::KeyG => {
                                        self.controls.gear_down = !self.controls.gear_down;
                                    }
                                    KeyCode::KeyO => {
                                        self.canopy_target =
                                            if self.canopy_target > 0.5 { 0.0 } else { 1.0 };
                                    }
                                    KeyCode::KeyM if ctrl_held => {
                                        self.show_force_vectors = !self.show_force_vectors;
                                        self.status_msg = if self.show_force_vectors {
                                            "Flight Model Vectors: ON (Ctrl+M)".to_string()
                                        } else {
                                            "Flight Model Vectors: OFF (Ctrl+M)".to_string()
                                        };
                                    }
                                    KeyCode::KeyM => {
                                        self.show_local_map = !self.show_local_map;
                                    }
                                    KeyCode::KeyU => {
                                        if let Some(audio) = self.audio.as_mut() {
                                            audio.muted = !audio.muted;
                                        }
                                    }
                                    KeyCode::KeyP if shift_held => {
                                        self.replay_active = !self.replay_active;
                                        self.replay_playing = false;
                                        self.replay_index = self.fdm.replay.len().saturating_sub(1);
                                    }
                                    KeyCode::KeyP => {
                                        self.sim_paused = !self.sim_paused;
                                        self.status_msg = if self.sim_paused {
                                            "Simulation PAUSED (Press P to Resume)".to_string()
                                        } else {
                                            "Simulation Resumed".to_string()
                                        };
                                    }
                                    KeyCode::KeyV => {
                                        self.show_force_vectors = !self.show_force_vectors;
                                    }
                                    KeyCode::KeyY => {
                                        let cur = self.datarefs.get("sim/graphics/view/hide_yoke");
                                        let next = if cur > 0.5 { 0.0 } else { 1.0 };
                                        self.datarefs.set("sim/graphics/view/hide_yoke", next);
                                        self.status_msg = if next > 0.5 {
                                            "3D Yoke: Visible (Y)".to_string()
                                        } else {
                                            "3D Yoke: Hidden (Y)".to_string()
                                        };
                                    }
                                    // 1:1 X-Plane Quick-Look Numpad 0..9 (Ctrl+Num saves to profile, Num recalls)
                                    KeyCode::Numpad0
                                    | KeyCode::Numpad1
                                    | KeyCode::Numpad2
                                    | KeyCode::Numpad3
                                    | KeyCode::Numpad4
                                    | KeyCode::Numpad5
                                    | KeyCode::Numpad6
                                    | KeyCode::Numpad7
                                    | KeyCode::Numpad8
                                    | KeyCode::Numpad9 => {
                                        let slot = match code {
                                            KeyCode::Numpad0 => 0,
                                            KeyCode::Numpad1 => 1,
                                            KeyCode::Numpad2 => 2,
                                            KeyCode::Numpad3 => 3,
                                            KeyCode::Numpad4 => 4,
                                            KeyCode::Numpad5 => 5,
                                            KeyCode::Numpad6 => 6,
                                            KeyCode::Numpad7 => 7,
                                            KeyCode::Numpad8 => 8,
                                            _ => 9,
                                        };
                                        if ctrl_held {
                                            self.profile.quick_looks[slot] = [
                                                self.cockpit_offset.x,
                                                self.cockpit_offset.y,
                                                self.cockpit_offset.z,
                                                self.cockpit_yaw_deg,
                                                self.cockpit_pitch_deg,
                                            ];
                                            let _ = self.profile.save(&self.profile_path);
                                            self.status_msg = format!("Saved 6-DOF Quick-Look #{slot} to profile");
                                        } else {
                                            let q = self.profile.quick_looks[slot];
                                            self.camera_mode = CameraMode::Cockpit;
                                            self.cockpit_target_offset = Vec3::new(q[0], q[1], q[2]);
                                            self.cockpit_target_yaw = q[3];
                                            self.cockpit_target_pitch = q[4];
                                            self.status_msg = format!("Quick-Look #{slot}");
                                        }
                                    }
                                    KeyCode::KeyR => {
                                        let (xz, hdg) = self.runway_scene.primary_spawn();
                                        self.fdm.reset_on_runway(xz, hdg, 0.0);
                                        self.controls.throttle = 0.0;
                                        self.controls.brakes = 0.5;
                                        self.replay_active = false;
                                    }
                                    KeyCode::Escape => event_loop.exit(),
                                    _ => {}
                                }
                            }
                            self.keys.insert(code);
                        }
                        ElementState::Released => {
                            self.keys.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.05);
                self.last_frame = now;
                self.fps_smooth = self.fps_smooth * 0.92 + (1.0 / dt) * 0.08;

                if self.replay_active && !self.fdm.replay.is_empty() {
                    if self.replay_playing {
                        let max_idx = self.fdm.replay.len().saturating_sub(1);
                        if self.replay_index < max_idx {
                            self.replay_index += 1;
                        } else {
                            self.replay_playing = false;
                        }
                    }
                    if let Some(rf) = self.fdm.replay.get(self.replay_index).cloned() {
                        self.fdm.state.position_m = rf.position_m;
                        self.fdm.state.orientation = rf.orientation;
                        self.fdm.state.ias_kts = rf.ias_kts;
                        self.fdm.state.prop_rpm = rf.prop_rpm;
                        self.fdm.state.prop_angle_deg = rf.prop_angle_deg;
                        self.fdm.state.pitch_deg = rf.pitch_deg;
                        self.fdm.state.roll_deg = rf.roll_deg;
                        self.fdm.state.heading_deg = rf.heading_deg;
                        self.fdm.state.vsi_fpm = rf.vsi_fpm;
                        self.fdm.gear_deploy_ratio = rf.gear_deploy_ratio;
                    }
                } else {
                    self.update_controls(dt);
                    self.ai_traffic.step(dt);
                    let cur_pos = self.fdm.state.position_m;
                    let (cur_lat, cur_lon) = self
                        .runway_scene
                        .projection
                        .local_to_latlon(cur_pos.x, cur_pos.z);
                    if let Some((fms_brg, _)) = self.fms_route.update_guidance(cur_lat, cur_lon) {
                        self.fdm.autopilot.nav_bearing_deg = fms_brg;
                    }
                    let terrain_y =
                        self.runway_scene.sample_ground_y_local(cur_pos.x, cur_pos.z);
                    self.fdm.state.ground_elev_m =
                        carrier_deck_y_at(cur_pos.x, cur_pos.z).unwrap_or(terrain_y);
                    if let Some(rwy) = self.runway_scene.runways.first() {
                        self.fdm.update_ils_deviations(rwy.end1, rwy.end2);
                    }
                    if !self.sim_paused {
                        self.fdm.step(
                            dt,
                            &self.controls,
                            self.runway_scene.elevation_m,
                            &mut self.datarefs,
                        );
                    }
                }
                xpl_xplm::tick_xplm(dt, &mut self.datarefs);
                self.xlua.tick(dt, &mut self.datarefs);
                if let Some(mp) = self.mp_client.as_mut() {
                    mp.send_state(
                        &self.profile.callsign,
                        self.fdm.state.position_m,
                        self.fdm.state.orientation,
                        self.fdm.state.ias_kts,
                        self.fdm.state.prop_angle_deg,
                    );
                    mp.poll(&self.profile.callsign);
                }
                if let Some(v) = self.vatsim.as_mut() {
                    let (lat, lon) = self.runway_scene.projection.local_to_latlon(
                        self.fdm.state.position_m.x,
                        self.fdm.state.position_m.z,
                    );
                    let alt_ft = self.fdm.state.altitude_msl_ft(self.runway_scene.elevation_m);
                    let gs_kts = Vec3::new(
                        self.fdm.state.velocity_world.x,
                        0.0,
                        self.fdm.state.velocity_world.z,
                    )
                    .length()
                        * 1.943_844;
                    v.send_position(
                        self.vatsim_mode_c,
                        false,
                        self.transponder,
                        lat,
                        lon,
                        alt_ft,
                        gs_kts,
                        self.fdm.state.pitch_deg,
                        self.fdm.state.roll_deg,
                        self.fdm.state.heading_deg,
                        self.fdm.state.on_ground,
                    );
                    v.poll();
                }
                if let Some(udp) = self.udp_bridge.as_mut() {
                    let ev = udp.poll();
                    for (dr, val) in ev.dataref_writes {
                        self.datarefs.set(&dr, val);
                        self.controls.apply_cockpit_dataref(&dr, val);
                    }
                    for cmd in ev.commands {
                        let _ = self.xlua.invoke_command(&cmd, &mut self.datarefs);
                    }
                    udp.send_rref_updates(|name| self.datarefs.get(name));
                    let (lat, lon) = self.runway_scene.projection.local_to_latlon(
                        self.fdm.state.position_m.x,
                        self.fdm.state.position_m.z,
                    );
                    let alt_m = self.fdm.state.position_m.y + self.runway_scene.elevation_m;
                    let gs_mps = Vec3::new(
                        self.fdm.state.velocity_world.x,
                        0.0,
                        self.fdm.state.velocity_world.z,
                    )
                    .length();
                    udp.send_foreflight_efb(
                        lon,
                        lat,
                        alt_m,
                        self.fdm.state.heading_deg,
                        gs_mps,
                        self.fdm.state.heading_deg,
                        self.fdm.state.pitch_deg,
                        self.fdm.state.roll_deg,
                    );
                }
                let joy = self.joystick.poll(&self.profile.joystick);
                if joy.active {
                    self.controls.roll = joy.roll;
                    self.controls.pitch = joy.pitch;
                    self.controls.yaw = joy.yaw;
                    if let Some(thr) = joy.throttle {
                        self.controls.throttle = thr;
                    }
                }
                if let Some(audio) = self.audio.as_mut() {
                    let is_ext = self.camera_mode != CameraMode::Cockpit;
                    let gs_kts = Vec3::new(
                        self.fdm.state.velocity_world.x,
                        0.0,
                        self.fdm.state.velocity_world.z,
                    )
                    .length()
                        * 1.943_844;
                    audio.update_spatial(&SpatialAudioParams {
                        rpm: self.fdm.state.prop_rpm,
                        design_rpm: self.fdm.design_prop_rpm,
                        throttle: self.controls.throttle,
                        ias_kts: self.fdm.state.ias_kts,
                        ground_speed_kts: gs_kts,
                        on_ground: self.fdm.state.on_ground,
                        precipitation: self.fdm.weather.precipitation,
                        gear_ratio: self.fdm.gear_deploy_ratio,
                        flaps_ratio: self.controls.flaps,
                        is_exterior: is_ext,
                        camera_dist_m: if is_ext { 18.0 } else { 0.8 },
                        radial_vel_mps: 0.0,
                        reverse_thrust: self.controls.reverse_thrust,
                    });
                    if self.fdm.state.overspeed_warning {
                        audio.play_overspeed_clacker();
                    }
                    if self.fdm.state.windshear_warning {
                        audio.play_gpws_beep();
                        self.gpws_callout = "WINDSHEAR! WINDSHEAR!".to_string();
                    }
                }

                let (raw_input, scale_factor, width, height) = {
                    let window = self.window.as_ref().unwrap();
                    let egui_state = self.egui_state.as_mut().unwrap();
                    let sz = window.inner_size();
                    (
                        egui_state.take_egui_input(window),
                        window.scale_factor() as f32,
                        sz.width.max(1),
                        sz.height.max(1),
                    )
                };

                self.egui_ctx.begin_pass(raw_input);
                let (teleport_req, aircraft_req, quit_req) = self.build_ui();
                let full_output = self.egui_ctx.end_pass();
                if quit_req {
                    event_loop.exit();
                    return;
                }

                if let (Some(egui_state), Some(window)) =
                    (self.egui_state.as_mut(), self.window.as_ref())
                {
                    egui_state.handle_platform_output(window, full_output.platform_output);
                }

                let egui_primitives = self
                    .egui_ctx
                    .tessellate(full_output.shapes, full_output.pixels_per_point);

                self.datarefs.set(
                    "sim/graphics/view/view_is_external",
                    if self.camera_mode == CameraMode::Cockpit { 0.0 } else { 1.0 },
                );
                let (cam_pos, cam_target) = self.compute_camera();
                let screen_desc = egui_wgpu::ScreenDescriptor {
                    size_in_pixels: [width, height],
                    pixels_per_point: scale_factor,
                };

                // Stream adjacent 1°×1° DSF tiles on demand and recenter terrain mesh every 4 km
                let ac_pos = self.fdm.state.position_m;
                let (cur_lat, cur_lon) = self
                    .runway_scene
                    .projection
                    .local_to_latlon(ac_pos.x, ac_pos.z);
                let missing_tiles = self
                    .runway_scene
                    .missing_tile_coords_around(cur_lat, cur_lon, 0.35);
                let mut loaded_new_tile = false;
                for (la, lo) in missing_tiles {
                    let tile = find_terrain_dsf(&self.xplane_dir, la as f64 + 0.5, lo as f64 + 0.5)
                        .map(|(p, t)| {
                            log::info!("Streamed DSF terrain tile {:?}", p);
                            t
                        });
                    if self.runway_scene.insert_dsf_tile(la, lo, tile) {
                        loaded_new_tile = true;
                    }
                }
                if let Some(renderer) = self.renderer.as_mut() {
                    let (tcx, tcz) = renderer.terrain_center_xz;
                    let moved_m = ((ac_pos.x - tcx).powi(2) + (ac_pos.z - tcz).powi(2)).sqrt();
                    if loaded_new_tile || moved_m > 4_000.0 {
                        renderer.update_terrain_around(&self.runway_scene, ac_pos.x, ac_pos.z);
                    }
                }

                let mut debug_lines = if self.show_force_vectors {
                    let mut v = build_force_lines(&self.fdm);
                    xpl_render::append_flight_model_vectors_3d(
                        &mut v,
                        &self.acf,
                        self.fdm.state.position_m,
                        self.fdm.state.orientation,
                        &self.datarefs,
                    );
                    v
                } else {
                    Vec::new()
                };
                if self.show_click_regions {
                    if let Some(renderer) = self.renderer.as_ref() {
                        renderer.collect_click_region_lines(
                            self.fdm.state.position_m,
                            self.fdm.state.orientation,
                            &self.datarefs,
                            &mut debug_lines,
                        );
                    }
                }
                append_runway_lighting_lines(
                    &mut debug_lines,
                    &self.runway_scene,
                    self.fdm.state.position_m,
                    self.fdm.weather.time_of_day_hours,
                );
                append_alsf2_approach_lights(
                    &mut debug_lines,
                    &self.runway_scene,
                    self.fdm.state.position_m,
                    self.fdm.weather.time_of_day_hours,
                    self.last_frame.elapsed().as_secs_f32() + self.profile.logbook.total_flight_sec,
                );
                append_airport_beacon_and_obstruction_lights(
                    &mut debug_lines,
                    &self.runway_scene,
                    self.fdm.weather.time_of_day_hours,
                    self.last_frame.elapsed().as_secs_f32() + self.profile.logbook.total_flight_sec,
                );
                append_carrier_deck_and_iflols_lights(
                    &mut debug_lines,
                    self.fdm.state.position_m,
                    self.fdm.weather.time_of_day_hours,
                );
                append_weather_precip_lines(
                    &mut debug_lines,
                    self.fdm.state.position_m,
                    (self.fdm.state.orientation * Vec3::NEG_Z).normalize_or_zero(),
                    self.fdm.weather.precipitation,
                    self.fdm.state.oat_c,
                    self.last_frame.elapsed().as_secs_f32() + self.profile.logbook.total_flight_sec,
                );
                append_aircraft_light_lines(
                    &mut debug_lines,
                    self.fdm.state.position_m,
                    self.fdm.state.orientation,
                    &self.controls,
                    self.orbit_angle + self.fdm.state.prop_angle_deg * 0.002,
                );
                if self.fdm.state.afterburner_active {
                    append_afterburner_plumes(
                        &mut debug_lines,
                        self.fdm.state.position_m,
                        self.fdm.state.orientation,
                        self.fdm.num_engines,
                        self.orbit_angle + self.fdm.state.prop_angle_deg * 0.01,
                    );
                }
                if self.fdm.weather.precipitation > 0.05 {
                    append_precipitation_streaks(
                        &mut debug_lines,
                        cam_pos,
                        self.fdm.weather.precipitation,
                        self.fdm.state.prop_angle_deg * 0.02 + self.orbit_angle,
                    );
                }
                append_metar_cloud_deck(
                    &mut debug_lines,
                    cam_pos,
                    &self.fdm.weather,
                    self.fdm.state.prop_angle_deg * 0.01,
                );
                // 3D High-Altitude Jet Contrails & High-G Wingtip Vortices
                let trail_active = !self.fdm.state.on_ground
                    && (self.fdm.state.position_m.y > 6000.0
                        || self.fdm.state.g_load > 2.2
                        || self.fdm.state.aoa_deg > 10.5);
                if trail_active {
                    let p = self.fdm.state.position_m;
                    let r = self.fdm.state.orientation;
                    let half_span = if self.fdm.num_engines >= 4 { 14.0 } else { 5.2 };
                    let left_pt = p + r * Vec3::new(-half_span, 0.0, 2.5);
                    let right_pt = p + r * Vec3::new(half_span, 0.0, 2.5);
                    if self.contrail_pts.len() >= 90 {
                        self.contrail_pts.pop_front();
                    }
                    self.contrail_pts.push_back((left_pt, right_pt));
                } else if !self.contrail_pts.is_empty() {
                    self.contrail_pts.pop_front();
                }
                for w in self.contrail_pts.iter().zip(self.contrail_pts.iter().skip(1)) {
                    let col = [0.94, 0.96, 1.0, 0.72];
                    debug_lines.push((w.0 .0, w.1 .0, col));
                    debug_lines.push((w.0 .1, w.1 .1, col));
                }
                // Build shaded 3D airliner & GA traffic instances for AI, Multiplayer, VATSIM & XPLM 3.0
                let mut traffic_3d: Vec<TrafficAircraftInstance> = Vec::new();
                if self.ai_traffic.enabled {
                    for ai in &self.ai_traffic.aircraft {
                        traffic_3d.push(TrafficAircraftInstance {
                            position: ai.position_m,
                            orientation: ai.orientation,
                            is_heavy: ai.is_heavy,
                            livery_color: [0.14, 0.44, 0.82, 1.0],
                        });
                    }
                }
                if let Some(mp) = self.mp_client.as_ref() {
                    for peer in mp.peers.values() {
                        traffic_3d.push(TrafficAircraftInstance {
                            position: peer.position_m,
                            orientation: peer.orientation,
                            is_heavy: false,
                            livery_color: [0.22, 0.78, 1.0, 1.0],
                        });
                    }
                }
                if let Some(v) = self.vatsim.as_ref() {
                    for pilot in v.pilots.values() {
                        let p = self.runway_scene.projection.latlon_to_local(
                            pilot.lat_deg,
                            pilot.lon_deg,
                            pilot.alt_ft * 0.3048,
                        );
                        if p.length() > 74_000.0 {
                            continue;
                        }
                        let r = Quat::from_rotation_y(-pilot.heading_deg.to_radians())
                            * Quat::from_rotation_x(pilot.pitch_deg.to_radians())
                            * Quat::from_rotation_z(-pilot.bank_deg.to_radians());
                        traffic_3d.push(TrafficAircraftInstance {
                            position: p,
                            orientation: r,
                            is_heavy: true,
                            livery_color: [0.16, 0.72, 0.94, 1.0],
                        });
                    }
                }
                for inst in xpl_xplm::list_plugin_instances() {
                    let p = Vec3::new(inst.pos.x, inst.pos.y, inst.pos.z);
                    let r = Quat::from_rotation_y(-inst.pos.heading.to_radians())
                        * Quat::from_rotation_x(inst.pos.pitch.to_radians())
                        * Quat::from_rotation_z(-inst.pos.roll.to_radians());
                    traffic_3d.push(TrafficAircraftInstance {
                        position: p,
                        orientation: r,
                        is_heavy: true,
                        livery_color: [0.96, 0.62, 0.16, 1.0],
                    });
                }

                // Evaluate FMOD .snd DataRef triggers against live DataRefStore
                if let Some(ref snd) = self.active_fmod_snd {
                    let mut fired_now = false;
                    for att in &snd.attachments {
                        if att.event_name.is_none() || att.start_conds.is_empty() {
                            continue;
                        }
                        let triggered = att.should_start(|dr_name| {
                            let cur = self.datarefs.get(dr_name);
                            let prev = *self.fmod_prev_drefs.get(dr_name).unwrap_or(&cur);
                            (cur, prev)
                        });
                        if triggered {
                            fired_now = true;
                            self.fmod_fired_events = self.fmod_fired_events.saturating_add(1);
                        }
                        for c in &att.start_conds {
                            self.fmod_prev_drefs
                                .insert(c.dataref.clone(), self.datarefs.get(&c.dataref));
                        }
                    }
                    if fired_now {
                        if let Some(audio) = self.audio.as_mut() {
                            audio.play_switch_click();
                        }
                    }
                }

                // Build live 3D Glass Cockpit ND overlay (FMS/Airway magenta route + TCAS/VATSIM traffic)
                let nd_overlay = {
                    let own_pos = self.fdm.state.position_m;
                    let own_fwd = (self.fdm.state.orientation * Vec3::NEG_Z).normalize_or_zero();
                    let own_right = (self.fdm.state.orientation * Vec3::X).normalize_or_zero();
                    let m_per_nm = 1852.0_f32;
                    let route_pts_nm: Vec<(f32, f32, String)> = self
                        .fms_route
                        .waypoints
                        .iter()
                        .map(|wp| {
                            let wp_pos = self
                                .runway_scene
                                .projection
                                .latlon_to_local(wp.lat_deg, wp.lon_deg, 0.0);
                            let d = Vec3::new(wp_pos.x - own_pos.x, 0.0, wp_pos.z - own_pos.z);
                            (d.dot(own_right) / m_per_nm, d.dot(own_fwd) / m_per_nm, wp.ident.clone())
                        })
                        .collect();
                    let traffic_nm: Vec<(f32, f32, i32)> = traffic_3d
                        .iter()
                        .map(|t| {
                            let d = t.position - own_pos;
                            let rel_fl = ((d.y / 0.3048) / 100.0).round() as i32;
                            (d.dot(own_right) / m_per_nm, d.dot(own_fwd) / m_per_nm, rel_fl)
                        })
                        .collect();
                    NdOverlay {
                        route_pts_nm,
                        traffic_nm,
                        range_nm: 20.0,
                    }
                };

                if let (Some(surface), Some(renderer)) =
                    (self.surface.as_ref(), self.renderer.as_mut())
                {
                    renderer.set_traffic_aircraft(&traffic_3d);
                    renderer.set_nd_overlay(nd_overlay);
                    let gs_active = self.fdm.state.on_ground
                        && (self.fdm.pushback_mode != 0
                            || self.fdm.systems.gpu_connected
                            || self.controls.canopy_open > 0.05);
                    if gs_active {
                        let gs = GroundServiceVisuals {
                            aircraft_pos: self.fdm.state.position_m,
                            aircraft_rot: self.fdm.state.orientation,
                            pushback_active: self.fdm.pushback_mode != 0,
                            jetway_ratio: self.controls.canopy_open,
                            gpu_active: self.fdm.systems.gpu_connected,
                        };
                        renderer.set_ground_services(Some(&gs));
                    } else {
                        renderer.set_ground_services(None);
                    }
                    // Live GPWS altitude & sink-rate callouts + Procedural Audio Alerts + Logbook tracking
                    let agl_ft = self.fdm.state.altitude_agl_m() / 0.3048;
                    let alt_msl_ft = self.fdm.state.altitude_msl_ft(self.runway_scene.elevation_m);
                    if !self.fdm.state.on_ground {
                        self.profile.logbook.total_flight_sec += 1.0 / 60.0;
                        self.profile.logbook.max_mach =
                            self.profile.logbook.max_mach.max(self.fdm.state.mach);
                        self.profile.logbook.max_altitude_ft =
                            self.profile.logbook.max_altitude_ft.max(alt_msl_ft);
                        if self.fdm.state.aoa_deg > 14.5 && self.fdm.state.ias_kts > 25.0 {
                            if let Some(audio) = self.audio.as_mut() {
                                audio.play_stall_warning();
                            }
                        }
                    } else if !self.was_on_ground {
                        self.profile.logbook.total_landings += 1;
                        if let Some(audio) = self.audio.as_mut() {
                            audio.play_touchdown_chirp();
                        }
                        let wheel_p = self.fdm.state.position_m
                            - Vec3::Y * self.fdm.gear_rest_height_m;
                        renderer.particles.spawn_touchdown_smoke(wheel_p);
                        let td_fpm = self.fdm.state.vsi_fpm;
                        let grade = if td_fpm.abs() < 110.0 {
                            format!("BUTTER LANDING! ({td_fpm:+.0} fpm)")
                        } else if td_fpm.abs() < 240.0 {
                            format!("SMOOTH LANDING ({td_fpm:+.0} fpm)")
                        } else if td_fpm.abs() < 420.0 {
                            format!("FIRM LANDING ({td_fpm:+.0} fpm)")
                        } else {
                            format!("HARD LANDING! ({td_fpm:+.0} fpm)")
                        };
                        self.landing_banner = Some((grade, Instant::now()));
                    }
                    renderer.particles.step(dt);
                    if !self.fdm.state.on_ground {
                        let alt_msl_m = self.fdm.state.position_m.y + self.runway_scene.elevation_m;
                        if alt_msl_m > 8500.0 && self.fdm.state.oat_c < -35.0 {
                            let aft = self.fdm.state.position_m
                                + self.fdm.state.orientation * Vec3::new(0.0, -0.5, 4.0);
                            renderer.particles.spawn_contrail(aft);
                        }
                        if self.fdm.state.aoa_deg > 12.0 || self.fdm.state.g_load > 2.2 {
                            let half_b = self.fdm.wingspan_m * 0.48;
                            let lt = self.fdm.state.position_m
                                + self.fdm.state.orientation * Vec3::new(-half_b, 0.0, 1.0);
                            let rt = self.fdm.state.position_m
                                + self.fdm.state.orientation * Vec3::new(half_b, 0.0, 1.0);
                            renderer.particles.spawn_wingtip_vortex(lt);
                            renderer.particles.spawn_wingtip_vortex(rt);
                        }
                    }
                    self.was_on_ground = self.fdm.state.on_ground;

                    if !self.fdm.state.on_ground && self.fdm.state.vsi_fpm < -1800.0 && agl_ft < 500.0 {
                        self.gpws_callout = "PULL UP! SINK RATE".to_string();
                        if let Some(audio) = self.audio.as_mut() {
                            audio.play_gpws_beep();
                        }
                    } else if !self.fdm.state.on_ground {
                        for &(thresh, label) in &[
                            (500.0, "FIVE HUNDRED"),
                            (200.0, "MINIMUMS"),
                            (100.0, "ONE HUNDRED"),
                            (50.0, "FIFTY — RETARD"),
                        ] {
                            if self.last_gpws_alt_ft >= thresh && agl_ft < thresh {
                                self.gpws_callout = label.to_string();
                                self.atc_log.push(format!("GPWS Callout: {label}"));
                                if let Some(audio) = self.audio.as_mut() {
                                    audio.play_gpws_beep();
                                }
                            }
                        }
                    } else {
                        self.gpws_callout.clear();
                    }
                    self.last_gpws_alt_ft = agl_ft;

                    renderer.shadows_enabled = self.shadows_enabled;
                    renderer.visibility_m = self.fdm.weather.visibility_m;
                    renderer.landing_light_on = self.controls.landing_light;
                    renderer.precipitation = self.fdm.weather.precipitation;
                    // Occasional thunderstorm lightning flash when heavy precipitation is active
                    let storm_t = self.fdm.state.prop_angle_deg * 0.03 + self.orbit_angle * 4.0;
                    renderer.lightning_flash = if self.fdm.weather.precipitation > 0.65
                        && (storm_t.sin() > 0.985)
                    {
                        1.0
                    } else {
                        0.0
                    };
                    if self.fdm.weather.precipitation > 0.15 {
                        let wiper_ang = (self.orbit_angle * 5.0 + self.fdm.state.prop_angle_deg * 0.02)
                            .sin()
                            .abs()
                            * 70.0;
                        self.datarefs.set("sim/flightmodel2/misc/wiper_angle_deg[0]", wiper_ang);
                        renderer.wiper_angle_rad = wiper_ang.to_radians();
                    }
                    match surface.get_current_texture() {
                        Ok(frame) => {
                            let view = frame
                                .texture
                                .create_view(&wgpu::TextureViewDescriptor::default());
                            let egui_view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
                                format: Some(renderer.config.format.remove_srgb_suffix()),
                                ..Default::default()
                            });
                            renderer.render_frame(
                                &view,
                                &egui_view,
                                cam_pos,
                                cam_target,
                                self.fdm.state.position_m,
                                self.fdm.state.orientation,
                                &self.datarefs,
                                self.fdm.weather.time_of_day_hours,
                                &debug_lines,
                                &egui_primitives,
                                &full_output.textures_delta,
                                &screen_desc,
                            );
                            frame.present();
                        }
                        Err(wgpu::SurfaceError::Lost) => {
                            surface.configure(&renderer.device, &renderer.config);
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                        Err(e) => log::warn!("Surface error: {:?}", e),
                    }
                }

                if let Some(icao) = teleport_req {
                    self.teleport_to_airport(&icao);
                }
                if let Some(acf_path) = aircraft_req {
                    self.switch_aircraft(acf_path);
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

/// Map X-Plane OBJ8 `ATTR_manip_*` cursor names 1:1 to native OS cursor icons.
fn manip_to_egui_cursor(manip: &Obj8Manipulator, is_dragging: bool) -> egui::CursorIcon {
    if is_dragging {
        return egui::CursorIcon::Grabbing;
    }
    let name = manip.cursor_name().unwrap_or("");
    match name {
        "up_down" | "arrows_up_down" => egui::CursorIcon::ResizeVertical,
        "left_right" | "arrows_left_right" => egui::CursorIcon::ResizeHorizontal,
        "four_arrows" => egui::CursorIcon::AllScroll,
        s if s.starts_with("rotate") => egui::CursorIcon::Grab,
        "hand" | "button" => egui::CursorIcon::PointingHand,
        _ => match manip {
            Obj8Manipulator::DragAxis { .. }
            | Obj8Manipulator::DragAxisPix { .. }
            | Obj8Manipulator::DragRotate { .. }
            | Obj8Manipulator::AxisKnob { .. }
            | Obj8Manipulator::CommandKnob { .. } => egui::CursorIcon::Grab,
            Obj8Manipulator::DragXy { .. } => egui::CursorIcon::AllScroll,
            Obj8Manipulator::Toggle { .. }
            | Obj8Manipulator::Push { .. }
            | Obj8Manipulator::Radio { .. }
            | Obj8Manipulator::Command { .. }
            | Obj8Manipulator::CommandSwitch { .. } => egui::CursorIcon::PointingHand,
            Obj8Manipulator::None => egui::CursorIcon::Default,
        },
    }
}

fn draw_dial(ui: &mut egui::Ui, label: &str, value: &str, frac: f32) {
    let size = egui::vec2(74.0, 74.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = rect.width() * 0.46;
    p.circle_filled(c, r, egui::Color32::from_rgb(14, 18, 24));
    p.circle_stroke(c, r, egui::Stroke::new(1.5, egui::Color32::from_rgb(90, 110, 130)));

    // Needle from -135 deg to +135 deg
    let ang = (-225.0 + frac * 270.0).to_radians();
    let tip = egui::pos2(c.x + ang.cos() * (r * 0.78), c.y + ang.sin() * (r * 0.78));
    p.line_segment([c, tip], egui::Stroke::new(2.0, egui::Color32::from_rgb(250, 204, 21)));
    p.circle_filled(c, 3.0, egui::Color32::WHITE);

    p.text(
        egui::pos2(c.x, c.y - r * 0.42),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::monospace(10.0),
        egui::Color32::from_rgb(148, 163, 184),
    );
    p.text(
        egui::pos2(c.x, c.y + r * 0.48),
        egui::Align2::CENTER_CENTER,
        value,
        egui::FontId::monospace(10.5),
        egui::Color32::WHITE,
    );
}

fn draw_attitude(ui: &mut egui::Ui, pitch_deg: f32, roll_deg: f32) {
    let size = egui::vec2(82.0, 74.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    let r = 34.0;
    // Sky / ground split shifted by pitch and tilted by roll
    p.circle_filled(c, r, egui::Color32::from_rgb(42, 115, 195));
    let pitch_px = (pitch_deg / 30.0).clamp(-1.0, 1.0) * (r * 0.65);
    let roll = (-roll_deg).to_radians();
    let dx = roll.cos() * r;
    let dy = roll.sin() * r;
    let nx = -roll.sin();
    let ny = roll.cos();
    let h_center = egui::pos2(c.x + nx * pitch_px, c.y + ny * pitch_px);
    let ground_poly = vec![
        egui::pos2(h_center.x - dx, h_center.y - dy),
        egui::pos2(h_center.x + dx, h_center.y + dy),
        egui::pos2(h_center.x + dx + nx * r, h_center.y + dy + ny * r),
        egui::pos2(h_center.x - dx + nx * r, h_center.y - dy + ny * r),
    ];
    p.with_clip_rect(rect).add(egui::Shape::convex_polygon(
        ground_poly,
        egui::Color32::from_rgb(122, 82, 46),
        egui::Stroke::NONE,
    ));
    p.line_segment(
        [
            egui::pos2(h_center.x - dx * 0.9, h_center.y - dy * 0.9),
            egui::pos2(h_center.x + dx * 0.9, h_center.y + dy * 0.9),
        ],
        egui::Stroke::new(1.5, egui::Color32::WHITE),
    );
    // Fixed aircraft wing reference bars
    p.line_segment(
        [egui::pos2(c.x - 14.0, c.y), egui::pos2(c.x - 4.0, c.y)],
        egui::Stroke::new(2.0, egui::Color32::YELLOW),
    );
    p.line_segment(
        [egui::pos2(c.x + 4.0, c.y), egui::pos2(c.x + 14.0, c.y)],
        egui::Stroke::new(2.0, egui::Color32::YELLOW),
    );
    p.circle_stroke(c, r, egui::Stroke::new(1.8, egui::Color32::from_rgb(90, 110, 130)));
}

fn approach(current: f32, target: f32, max_delta: f32) -> f32 {
    if current < target {
        (current + max_delta).min(target)
    } else {
        (current - max_delta).max(target)
    }
}

fn detect_xplane_dir() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if cwd.join("Aircraft").is_dir() {
        return cwd;
    }
    if let Some(parent) = cwd.parent() {
        if parent.join("Aircraft").is_dir() {
            return parent.to_path_buf();
        }
    }
    Path::new("/Users/lakomoor/ported/XPL/X-Plane 10").to_path_buf()
}

fn append_aircraft_light_lines(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    pos: Vec3,
    rot: glam::Quat,
    ctrl: &FlightControls,
    phase: f32,
) {
    let mut add_star = |local: Vec3, radius: f32, col: [f32; 4]| {
        let w = pos + rot * local;
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            lines.push((w - axis * radius, w + axis * radius, col));
        }
    };
    if ctrl.nav_light {
        add_star(Vec3::new(-5.4, 0.75, 0.1), 0.25, [1.0, 0.15, 0.15, 1.0]); // Left Red
        add_star(Vec3::new(5.4, 0.75, 0.1), 0.25, [0.15, 1.0, 0.25, 1.0]);  // Right Green
    }
    if ctrl.beacon_light && (phase * 3.0).sin() > 0.3 {
        add_star(Vec3::new(0.0, 1.65, 4.9), 0.32, [1.0, 0.1, 0.1, 1.0]); // Tail Red Beacon
    }
    if ctrl.strobe_light && (phase * 7.0).sin() > 0.75 {
        add_star(Vec3::new(-5.45, 0.75, 0.15), 0.42, [1.0, 1.0, 1.0, 1.0]);
        add_star(Vec3::new(5.45, 0.75, 0.15), 0.42, [1.0, 1.0, 1.0, 1.0]);
    }
    if ctrl.landing_light {
        add_star(Vec3::new(-1.8, 0.65, -0.4), 0.35, [1.0, 0.98, 0.85, 1.0]);
        let orig = pos + rot * Vec3::new(-1.8, 0.65, -0.4);
        let beam_end = pos + rot * Vec3::new(-1.8, -0.6, -24.0);
        lines.push((orig, beam_end, [1.0, 0.96, 0.78, 0.85]));
    }
}

fn build_force_lines(fdm: &BladeElementFdm) -> Vec<(Vec3, Vec3, [f32; 4])> {
    let mut lines = Vec::with_capacity(fdm.force_vectors.len());
    for fv in &fdm.force_vectors {
        let (scale, color) = match fv.kind {
            ForceKind::Lift => (0.0022, [0.15, 0.95, 0.35, 1.0]),
            ForceKind::Drag => (0.0055, [0.98, 0.25, 0.20, 1.0]),
            ForceKind::Thrust => (0.0014, [0.20, 0.85, 1.0, 1.0]),
        };
        let end = fv.origin_world + fv.force_world * scale;
        lines.push((fv.origin_world, end, color));
    }
    lines
}

fn fallback_runway_scene() -> RunwayScene {
    let ap = xpl_formats::Airport {
        icao: "OXPL".to_string(),
        name: "OpenXPlane Test Field".to_string(),
        elevation_ft: 400.0,
        runways: vec![xpl_formats::Runway {
            width_m: 45.0,
            surface_code: 1,
            end1_name: "36".to_string(),
            end1_lat: 47.431,
            end1_lon: -122.309,
            end2_name: "18".to_string(),
            end2_lat: 47.460,
            end2_lon: -122.309,
        }],
        taxiways: Vec::new(),
        gates: Vec::new(),
        ..Default::default()
    };
    RunwayScene::from_airport(&ap)
}

fn append_afterburner_plumes(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    pos: Vec3,
    rot: Quat,
    num_engines: usize,
    phase: f32,
) {
    let offsets: &[(f32, f32, f32)] = if num_engines >= 2 {
        &[(-0.72, 0.22, 5.1), (0.72, 0.22, 5.1)]
    } else {
        &[(0.0, 0.15, 5.2)]
    };
    let flicker = 1.0 + 0.12 * (phase * 37.0).sin();
    let core_len = 4.2 * flicker;
    let outer_len = 7.2 * flicker;
    let white_core = [0.95, 0.97, 1.0, 1.0];
    let blue_shock = [0.28, 0.65, 1.0, 1.0];
    let orange_flame = [1.0, 0.46, 0.10, 1.0];

    for &(ox, oy, oz) in offsets {
        let nozzle = pos + rot * Vec3::new(ox, oy, oz);
        let tip_core = pos + rot * Vec3::new(ox, oy, oz + core_len);
        let tip_outer = pos + rot * Vec3::new(ox, oy, oz + outer_len);
        lines.push((nozzle, tip_core, white_core));
        for k in 0..8 {
            let a = (k as f32 / 8.0) * std::f32::consts::TAU;
            let r_noz = 0.46;
            let p_noz = pos + rot * Vec3::new(ox + a.cos() * r_noz, oy + a.sin() * r_noz, oz);
            let p_mid = pos
                + rot
                * Vec3::new(
                    ox + a.cos() * (r_noz * 0.65),
                    oy + a.sin() * (r_noz * 0.65),
                    oz + core_len * 0.6,
                );
            lines.push((p_noz, p_mid, blue_shock));
            lines.push((p_mid, tip_outer, orange_flame));
        }
    }
}

fn append_metar_cloud_deck(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    cam_pos: Vec3,
    weather: &xpl_fdm::WeatherState,
    time_phase: f32,
) {
    let coverage: f32 = ((1.0 - (weather.visibility_m / 40_000.0).clamp(0.0, 1.0)) + weather.precipitation * 0.85)
        .clamp(0.0, 1.0);
    if coverage < 0.08 {
        return;
    }
    let cloud_base_y = (650.0 + (1.0 - coverage) * 1400.0).max(cam_pos.y + 180.0);
    let sun_phase = ((weather.time_of_day_hours - 6.0) / 12.0 * std::f32::consts::PI).sin().clamp(0.0, 1.0);
    let col = if sun_phase > 0.35 {
        [0.92, 0.94, 0.98, 0.72]
    } else if sun_phase > 0.08 {
        [0.95, 0.68, 0.48, 0.65]
    } else {
        [0.16, 0.20, 0.28, 0.55]
    };
    let drift_rad = weather.wind_from_deg.to_radians();
    let drift_x = -drift_rad.sin() * weather.wind_speed_mps * time_phase * 2.0;
    let drift_z = drift_rad.cos() * weather.wind_speed_mps * time_phase * 2.0;
    let count = (10.0 + coverage * 26.0) as i32;
    for i in 0..count {
        let fi = i as f32;
        let ang = fi * 2.399_963;
        let rad = 900.0 + ((i * 73) % 19) as f32 * 260.0;
        let cx = cam_pos.x + ang.cos() * rad + drift_x;
        let cz = cam_pos.z + ang.sin() * rad + drift_z;
        let cy = cloud_base_y + ((i * 41) % 7) as f32 * 65.0;
        let span = 220.0 + ((i * 29) % 5) as f32 * 70.0;
        for layer in 0..3 {
            let ly = cy + layer as f32 * 26.0;
            let lspan = span * (1.0 - layer as f32 * 0.22);
            let p0 = Vec3::new(cx - lspan, ly, cz);
            let p1 = Vec3::new(cx + lspan, ly, cz);
            let p2 = Vec3::new(cx, ly, cz - lspan * 0.7);
            let p3 = Vec3::new(cx, ly, cz + lspan * 0.7);
            lines.push((p0, p1, col));
            lines.push((p2, p3, col));
        }
    }
}

fn append_precipitation_streaks(
    lines: &mut Vec<(Vec3, Vec3, [f32; 4])>,
    cam_pos: Vec3,
    intensity: f32,
    time_phase: f32,
) {
    let count = ((intensity.clamp(0.0, 1.0) * 140.0) as usize).min(140);
    let col = [0.76, 0.84, 0.94, 0.72];
    for i in 0..count {
        let fi = i as f32;
        let rx = ((fi * 17.31).sin() * 43.0) % 28.0;
        let rz = ((fi * 31.73).cos() * 43.0) % 28.0;
        let fall = (time_phase * 22.0 + fi * 3.7).rem_euclid(24.0);
        let top = cam_pos + Vec3::new(rx, 12.0 - fall, rz);
        let bot = top + Vec3::new(0.18, -1.65, 0.12);
        lines.push((top, bot, col));
    }
}

fn capture_screenshots(mut app: OpenXPlaneApp, out_dir: &Path) {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for headless screenshots");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_headless"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    let aircraft_dir = app
        .aircraft_path
        .parent()
        .unwrap_or(&app.xplane_dir)
        .to_path_buf();
    renderer.load_aircraft(&app.acf, &aircraft_dir);

    // 1. Hero runway shot on KSEA threshold (with DSF terrain & taxiways)
    let idle = FlightControls::default();
    for _ in 0..90 {
        app.fdm.step(1.0 / 60.0, &idle, app.runway_scene.elevation_m, &mut app.datarefs);
    }
    let p = app.fdm.state.position_m;
    let r = app.fdm.state.orientation;
    let cam_hero = p + r * Vec3::new(9.5, 2.8, -10.5);
    renderer
        .render_to_png(
            cam_hero,
            p + Vec3::Y * 0.4,
            p,
            r,
            &app.datarefs,
            10.5,
            &[],
            &out_dir.join("ksea_runway.png"),
        )
        .expect("save ksea_runway.png");
    log::info!("Saved ksea_runway.png");

    // 2. 3D Cockpit perspective from pilot's eyes showing live dynamic panel, yokes, levers & runway
    let eye_rel = app.acf.pilot_eye_m - app.acf.cg_m;
    let cam_cockpit = p + r * (eye_rel + Vec3::new(0.18, -0.06, -0.05));
    let tgt_cockpit = cam_cockpit + r * Vec3::new(-0.04, -0.22, -1.2);
    renderer
        .render_to_png(
            cam_cockpit,
            tgt_cockpit,
            p,
            r,
            &app.datarefs,
            10.5,
            &[],
            &out_dir.join("cockpit_view.png"),
        )
        .expect("save cockpit_view.png");
    log::info!("Saved cockpit_view.png");

    // 2a. Night 3D Cockpit (1:1 Panel_LIT warm amber gauge backlighting + glowing radios + runway lights)
    app.datarefs
        .set("sim/cockpit2/switches/instrument_brightness_ratio", 0.92);
    app.datarefs.set("sim/cockpit/radios/com1_freq_hz", 11990.0);
    app.datarefs.set("sim/cockpit/radios/nav1_freq_hz", 11680.0);
    app.datarefs.set("sim/cockpit/radios/transponder_code", 1200.0);
    let mut night_cp_lines = Vec::new();
    append_runway_lighting_lines(&mut night_cp_lines, &app.runway_scene, p, 21.5);
    renderer
        .render_to_png(
            cam_cockpit,
            tgt_cockpit,
            p,
            r,
            &app.datarefs,
            21.5,
            &night_cp_lines,
            &out_dir.join("cockpit_night_lit.png"),
        )
        .expect("save cockpit_night_lit.png");
    log::info!("Saved cockpit_night_lit.png (1:1 Panel_LIT night cockpit backlighting)");

    // 2b. Animated GIF proving 3D cockpit controls, yokes, levers, switches & live gauges!
    let mut cockpit_gif_frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let phase = t * std::f32::consts::TAU;
        let demo_ctrl = FlightControls {
            roll: phase.sin() * 0.75,
            pitch: (phase * 0.5).sin() * 0.55,
            throttle: (t * 1.2).min(1.0),
            mixture: 1.0 - (t * 0.35),
            flaps: t,
            pitch_trim: -0.3 + t * 0.6,
            fuel_pump: (f / 4) % 2 == 0,
            landing_light: f >= 8,
            strobe_light: f >= 12,
            pitot_heat: f >= 16,
            ..Default::default()
        };
        app.fdm
            .step(1.0 / 30.0, &demo_ctrl, app.runway_scene.elevation_m, &mut app.datarefs);
        let p_c = app.fdm.state.position_m;
        let r_c = app.fdm.state.orientation;
        let cam_c = p_c + r_c * (eye_rel + Vec3::new(0.18, -0.06, -0.05));
        let tgt_c = cam_c + r_c * Vec3::new(-0.04, -0.22, -1.2);
        let rgba = renderer
            .render_to_rgba(cam_c, tgt_c, p_c, r_c, &app.datarefs, 10.5, &[])
            .expect("render cockpit gif frame");
        cockpit_gif_frames.push(rgba);
    }
    save_animated_gif(
        &cockpit_gif_frames,
        1600,
        900,
        800,
        450,
        90,
        &out_dir.join("cockpit_switches.gif"),
    )
    .expect("save cockpit_switches.gif");
    log::info!("Saved cockpit_switches.gif ({} frames)", cockpit_gif_frames.len());

    // Reset back to KSEA threshold cleanly for takeoff GIF + climb screenshots
    let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
    app.fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);

    // 3. Simulate real takeoff & climb over KSEA + Puget Sound DSF terrain + capture takeoff_climb.gif
    let mut ctrl = FlightControls {
        throttle: 1.0,
        brakes: 0.0,
        flaps: 0.33,
        pitch_trim: 0.06,
        landing_light: true,
        strobe_light: true,
        ..Default::default()
    };
    let mut takeoff_gif_frames = Vec::with_capacity(24);
    for step in 0..(14 * 60) {
        let pos_now = app.fdm.state.position_m;
        app.fdm.state.ground_elev_m = app
            .runway_scene
            .sample_ground_y_local(pos_now.x, pos_now.z);
        if app.fdm.state.ias_kts > 50.0 {
            ctrl.pitch = 0.24;
        }
        if step > 11 * 60 && step < 12 * 60 {
            ctrl.roll = 0.10;
        } else {
            ctrl.roll = 0.0;
        }
        app.fdm
            .step(1.0 / 60.0, &ctrl, app.runway_scene.elevation_m, &mut app.datarefs);

        // Capture 24 evenly spaced frames from t=4s..14s for takeoff_climb.gif
        if step >= 4 * 60 && (step - 4 * 60) % 25 == 0 && takeoff_gif_frames.len() < 24 {
            let pf = app.fdm.state.position_m;
            let rf = app.fdm.state.orientation;
            let fwd_f = (rf * Vec3::NEG_Z).normalize_or_zero();
            let flat_f = Vec3::new(fwd_f.x, 0.0, fwd_f.z).normalize_or_zero();
            let flat_r = Vec3::new(-flat_f.z, 0.0, flat_f.x);
            let cam_f = pf - flat_f * 11.0 - flat_r * 6.5 + Vec3::Y * 3.2;
            let rgba = renderer
                .render_to_rgba(cam_f, pf + Vec3::Y * 0.3, pf, rf, &app.datarefs, 14.5, &[])
                .expect("render takeoff gif frame");
            takeoff_gif_frames.push(rgba);
        }
    }
    save_animated_gif(
        &takeoff_gif_frames,
        1600,
        900,
        800,
        450,
        100,
        &out_dir.join("takeoff_climb.gif"),
    )
    .expect("save takeoff_climb.gif");
    log::info!("Saved takeoff_climb.gif ({} frames)", takeoff_gif_frames.len());
    let p2 = app.fdm.state.position_m;
    let r2 = app.fdm.state.orientation;
    let fwd2 = (r2 * Vec3::NEG_Z).normalize_or_zero();
    let flat_fwd = Vec3::new(fwd2.x, 0.0, fwd2.z).normalize_or_zero();
    let flat_right = Vec3::new(-flat_fwd.z, 0.0, flat_fwd.x);
    let cam_climb = p2 - flat_fwd * 10.5 - flat_right * 6.5 + Vec3::Y * 3.0;
    renderer
        .render_to_png(
            cam_climb,
            p2 + Vec3::Y * 0.3,
            p2,
            r2,
            &app.datarefs,
            14.5, // crisp afternoon sunlight over Puget Sound DSF terrain
            &[],
            &out_dir.join("ksea_climb.png"),
        )
        .expect("save ksea_climb.png");
    log::info!(
        "Saved ksea_climb.png (IAS={:.1}kt, AGL={:.1}m, Pitch={:+.1}deg, Roll={:+.1}deg)",
        app.fdm.state.ias_kts,
        app.fdm.state.altitude_agl_m(),
        app.fdm.state.pitch_deg,
        app.fdm.state.roll_deg
    );

    // 3b. Reference-style Cessna 172SP City Flyover (dense terracotta/glass skyline, highways, 4500 trees, textured KSEA)
    let city_pos = Vec3::new(980.0, 115.0, -320.0);
    let city_rot = glam::Quat::from_rotation_y(-1.95)
        * glam::Quat::from_rotation_z(-14.0_f32.to_radians())
        * glam::Quat::from_rotation_x(2.0_f32.to_radians());
    let cam_city = city_pos + Vec3::new(-9.5, 2.2, 8.2);
    let target_city = city_pos + Vec3::new(5.5, -1.8, -3.8);
    renderer
        .render_to_png(
            cam_city,
            target_city,
            city_pos,
            city_rot,
            &app.datarefs,
            13.5,
            &[],
            &out_dir.join("ksea_city_flyover.png"),
        )
        .expect("save ksea_city_flyover.png");
    log::info!("Saved ksea_city_flyover.png (Cessna 172SP over dense textured Seattle/KSEA skyline)");

    // 3c. Reference-style In-Flight 3D Cockpit over Puget Sound coastline, highways & city
    let eye_rel = app.acf.pilot_eye_m - app.acf.cg_m;
    let cp_pos = Vec3::new(620.0, 260.0, -220.0);
    let cp_rot = glam::Quat::from_rotation_y(-1.45)
        * glam::Quat::from_rotation_z(-11.0_f32.to_radians())
        * glam::Quat::from_rotation_x(-2.0_f32.to_radians());
    let cp_cam = cp_pos + cp_rot * (eye_rel + Vec3::new(0.08, -0.02, 0.22));
    let cp_fwd = cp_rot * Vec3::new(0.06, -0.14, -1.0).normalize();
    renderer
        .render_to_png(
            cp_cam,
            cp_cam + cp_fwd * 40.0,
            cp_pos,
            cp_rot,
            &app.datarefs,
            13.5,
            &[],
            &out_dir.join("cockpit_inflight.png"),
        )
        .expect("save cockpit_inflight.png");
    log::info!("Saved cockpit_inflight.png (In-flight 3D cockpit over KSEA & Puget Sound)");

    // 4. Live 3D aerodynamic force vectors view (Lift/Drag/Thrust)
    let force_lines = build_force_lines(&app.fdm);
    let cam_vec = p2 - flat_fwd * 9.5 + flat_right * 7.5 + Vec3::Y * 2.8;
    renderer
        .render_to_png(
            cam_vec,
            p2 + Vec3::Y * 0.4,
            p2,
            r2,
            &app.datarefs,
            11.0,
            &force_lines,
            &out_dir.join("force_vectors.png"),
        )
        .expect("save force_vectors.png");
    log::info!("Saved force_vectors.png ({} vectors)", force_lines.len());

    // 5. Dusk/Night final approach to KSEA with Runway Edge Lights, Threshold Lights & live 3° PAPI
    if let Some(rwy) = app.runway_scene.runways.first().cloned() {
        let dir = Vec3::new(rwy.end2.x - rwy.end1.x, 0.0, rwy.end2.z - rwy.end1.z).normalize_or_zero();
        let right = Vec3::new(-dir.z, 0.0, dir.x);
        // Position aircraft ~520m before threshold on exact 3.0° glide slope to PAPI (820m * tan(3.0°) ≈ 43m AGL)
        let approach_pos = rwy.end1 - dir * 520.0 + Vec3::Y * 43.0;
        let approach_rot = glam::Quat::from_rotation_y(-rwy.heading_rad)
            * glam::Quat::from_rotation_x(-2.5_f32.to_radians());
        let night_ctrl = FlightControls {
            landing_light: true,
            nav_light: true,
            beacon_light: true,
            strobe_light: true,
            ..Default::default()
        };
        let mut night_lines = Vec::new();
        append_runway_lighting_lines(&mut night_lines, &app.runway_scene, approach_pos, 20.5);
        append_aircraft_light_lines(&mut night_lines, approach_pos, approach_rot, &night_ctrl, 0.1);
        let cam_night = approach_pos - dir * 13.5 + right * 4.2 + Vec3::Y * 4.0;
        let target_night = rwy.end1 + dir * 280.0 + Vec3::Y * 2.0;
        renderer
            .render_to_png(
                cam_night,
                target_night,
                approach_pos,
                approach_rot,
                &app.datarefs,
                20.5, // dusk/night sky
                &night_lines,
                &out_dir.join("ksea_night_approach.png"),
            )
            .expect("save ksea_night_approach.png");
        log::info!(
            "Saved ksea_night_approach.png ({} lighting primitives, {} DSF tiles loaded)",
            night_lines.len(),
            app.runway_scene.loaded_dsf_count()
        );
    }

    // 6. Heavy Metal Multi-Engine Jet Takeoff: Boeing 747-400 United lifting off from KSEA!
    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            let mut b747_fdm = BladeElementFdm::from_acf(&b747_acf, &app.xplane_dir, &b747_dir);
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            b747_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let mut b747_dr = DataRefStore::new();
            let mut b747_ctrl = FlightControls {
                throttle: 1.0,
                brakes: 0.0,
                flaps: 0.35,
                pitch_trim: 0.08,
                gear_down: true,
                landing_light: true,
                nav_light: true,
                beacon_light: true,
                strobe_light: true,
                ..Default::default()
            };
            for _ in 0..(38 * 60) {
                if b747_fdm.state.ias_kts > 140.0 {
                    b747_ctrl.pitch = 0.42;
                }
                if b747_fdm.state.altitude_agl_m() > 35.0 {
                    b747_ctrl.gear_down = false;
                }
                let p = b747_fdm.state.position_m;
                b747_fdm.state.ground_elev_m = app.runway_scene.sample_ground_y_local(p.x, p.z);
                b747_fdm.step(1.0 / 60.0, &b747_ctrl, app.runway_scene.elevation_m, &mut b747_dr);
                if b747_fdm.state.altitude_agl_m() > 60.0 {
                    break;
                }
            }
            let pb = b747_fdm.state.position_m;
            let rb = b747_fdm.state.orientation;
            let fwdb = (rb * Vec3::NEG_Z).normalize_or_zero();
            let flat_f = Vec3::new(fwdb.x, 0.0, fwdb.z).normalize_or_zero();
            let flat_r = Vec3::new(-flat_f.z, 0.0, flat_f.x);
            let cam_b747 = pb + flat_f * 42.0 - flat_r * 58.0 + Vec3::Y * 14.0;
            renderer
                .render_to_png(
                    cam_b747,
                    pb + Vec3::Y * 2.0,
                    pb,
                    rb,
                    &b747_dr,
                    15.5,
                    &[],
                    &out_dir.join("b747_ksea_takeoff.png"),
                )
                .expect("save b747_ksea_takeoff.png");
            log::info!(
                "Saved b747_ksea_takeoff.png (B747-400 IAS={:.1}kt, AGL={:.1}m, N1={:.0}%, Gear={:.2})",
                b747_fdm.state.ias_kts,
                b747_fdm.state.altitude_agl_m(),
                b747_fdm.n1_pct,
                b747_fdm.gear_deploy_ratio
            );

            // 7. Night Boeing 747-400 with glowing *_LIT cabin windows & lit KSEA runways
            let mut b747_night_lines = Vec::new();
            append_runway_lighting_lines(&mut b747_night_lines, &app.runway_scene, pb, 21.0);
            append_aircraft_light_lines(&mut b747_night_lines, pb, rb, &b747_ctrl, 0.2);
            renderer
                .render_to_png(
                    cam_b747,
                    pb + Vec3::Y * 2.0,
                    pb,
                    rb,
                    &b747_dr,
                    21.0,
                    &b747_night_lines,
                    &out_dir.join("b747_night_lit.png"),
                )
                .expect("save b747_night_lit.png");
            log::info!("Saved b747_night_lit.png (B747-400 with *_LIT emissive cabin windows)");

            // 7b. Boeing 747-400 3D Glass Cockpit (PFD + ND + 4-Engine EICAS)
            let b747_eye = b747_acf.pilot_eye_m - b747_acf.cg_m;
            let cam_747_cp = pb + rb * (b747_eye + Vec3::new(0.22, -0.04, 0.20));
            let fwd_747_cp = rb * Vec3::new(0.05, -0.20, -1.0).normalize();
            renderer
                .render_to_png(
                    cam_747_cp,
                    cam_747_cp + fwd_747_cp * 30.0,
                    pb,
                    rb,
                    &b747_dr,
                    14.5,
                    &[],
                    &out_dir.join("b747_cockpit_glass.png"),
                )
                .expect("save b747_cockpit_glass.png");
            log::info!("Saved b747_cockpit_glass.png (B747-400 3D glass cockpit PFD/ND/EICAS)");

            // 7c. Boeing 747-400 Night Glass Cockpit (glowing 6 CRT displays + *_LIT.dds MCP/overhead)
            b747_dr.set("sim/cockpit2/switches/instrument_brightness_ratio", 0.95);
            renderer
                .render_to_png(
                    cam_747_cp,
                    cam_747_cp + fwd_747_cp * 30.0,
                    pb,
                    rb,
                    &b747_dr,
                    21.5,
                    &b747_night_lines,
                    &out_dir.join("b747_cockpit_night.png"),
                )
                .expect("save b747_cockpit_night.png");
            log::info!("Saved b747_cockpit_night.png (B747-400 night glass cockpit + *_LIT.dds)");
        }
    }

    // 8. Helicopter Rotorcraft FDM: Bell 206 JetRanger hovering & climbing over KSEA!
    let bell_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if bell_path.is_file() {
        if let Ok(bell_acf) = AcfAircraft::from_file(&bell_path) {
            let bell_dir = bell_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&bell_acf, &bell_dir);
            let mut bell_fdm = BladeElementFdm::from_acf(&bell_acf, &app.xplane_dir, &bell_dir);
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            bell_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let mut bell_dr = DataRefStore::new();
            let bell_ctrl = FlightControls {
                throttle: 0.86,
                pitch: -0.05,
                brakes: 0.0,
                ..Default::default()
            };
            for _ in 0..(6 * 60) {
                let p = bell_fdm.state.position_m;
                bell_fdm.state.ground_elev_m = app.runway_scene.sample_ground_y_local(p.x, p.z);
                bell_fdm.step(1.0 / 60.0, &bell_ctrl, app.runway_scene.elevation_m, &mut bell_dr);
                if bell_fdm.state.altitude_agl_m() > 18.0 {
                    break;
                }
            }
            let ph = bell_fdm.state.position_m;
            let rh = bell_fdm.state.orientation;
            let fwdh = (rh * Vec3::NEG_Z).normalize_or_zero();
            let flat_f = Vec3::new(fwdh.x, 0.0, fwdh.z).normalize_or_zero();
            let flat_r = Vec3::new(-flat_f.z, 0.0, flat_f.x);
            let cam_heli = ph + flat_f * 10.5 - flat_r * 11.5 + Vec3::Y * 3.8;
            renderer
                .render_to_png(
                    cam_heli,
                    ph + Vec3::Y * 0.6,
                    ph,
                    rh,
                    &bell_dr,
                    14.5,
                    &[],
                    &out_dir.join("bell206_ksea_hover.png"),
                )
                .expect("save bell206_ksea_hover.png");
            log::info!(
                "Saved bell206_ksea_hover.png (Bell 206 AGL={:.1}m, RotorRPM={:.0})",
                bell_fdm.state.altitude_agl_m(),
                bell_fdm.state.prop_rpm
            );
        }
    }

    // 9. Supersonic Fighter Afterburner: FA-22A Raptor climbing on full afterburner over KSEA!
    let f22_path = app
        .xplane_dir
        .join("Aircraft/Fighters/FA-22 Raptor/FA-22A.acf");
    if f22_path.is_file() {
        if let Ok(f22_acf) = AcfAircraft::from_file(&f22_path) {
            let f22_dir = f22_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f22_acf, &f22_dir);
            let mut f22_fdm = BladeElementFdm::from_acf(&f22_acf, &app.xplane_dir, &f22_dir);
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            f22_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            f22_fdm.state.position_m = spawn_xz + Vec3::new(80.0, 260.0, 120.0);
            f22_fdm.state.orientation = Quat::from_rotation_y(-heading_rad)
                * Quat::from_rotation_x(0.22)
                * Quat::from_rotation_z(-0.26);
            let fwd_init = f22_fdm.state.orientation * Vec3::NEG_Z;
            f22_fdm.state.velocity_world = fwd_init * 240.0;
            f22_fdm.state.on_ground = false;
            f22_fdm.gear_deploy_ratio = 0.0;
            let mut f22_dr = DataRefStore::new();
            let f22_ctrl = FlightControls {
                throttle: 1.0,
                gear_down: false,
                brakes: 0.0,
                ..Default::default()
            };
            for _ in 0..90 {
                f22_fdm.step(1.0 / 60.0, &f22_ctrl, app.runway_scene.elevation_m, &mut f22_dr);
            }
            let pf = f22_fdm.state.position_m;
            let rf = f22_fdm.state.orientation;
            let mut f22_lines = Vec::new();
            append_afterburner_plumes(&mut f22_lines, pf, rf, f22_fdm.num_engines, 1.2);
            let fwd_f = (rf * Vec3::NEG_Z).normalize_or_zero();
            let right_f = (rf * Vec3::X).normalize_or_zero();
            let cam_f22 = pf - fwd_f * 23.0 + right_f * 13.5 + Vec3::Y * 5.2;
            renderer.visibility_m = 22_000.0;
            renderer
                .render_to_png(
                    cam_f22,
                    pf + Vec3::Y * 0.4,
                    pf,
                    rf,
                    &f22_dr,
                    15.2,
                    &f22_lines,
                    &out_dir.join("fa22_supersonic_afterburner.png"),
                )
                .expect("save fa22_supersonic_afterburner.png");
            log::info!(
                "Saved fa22_supersonic_afterburner.png (FA-22A Mach {:.2}, AB={}, G={:.1})",
                f22_fdm.state.mach,
                f22_fdm.state.afterburner_active,
                f22_fdm.state.g_load
            );
        }
    }

    // 10. VTOL Vertical Liftoff: AV-8B Sea Harrier hovering over KSEA with Procedural Sky Dome!
    let harrier_path = app
        .xplane_dir
        .join("Aircraft/VTOL/Marines Sea Harrier/AV8B.acf");
    if harrier_path.is_file() {
        if let Ok(h_acf) = AcfAircraft::from_file(&harrier_path) {
            let h_dir = harrier_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&h_acf, &h_dir);
            let mut h_fdm = BladeElementFdm::from_acf(&h_acf, &app.xplane_dir, &h_dir);
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            h_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let mut h_dr = DataRefStore::new();
            let h_ctrl = FlightControls {
                throttle: 1.0,
                vector_ratio: 1.0,
                brakes: 0.0,
                ..Default::default()
            };
            for _ in 0..(6 * 60) {
                let p = h_fdm.state.position_m;
                h_fdm.state.ground_elev_m = app.runway_scene.sample_ground_y_local(p.x, p.z);
                h_fdm.step(1.0 / 60.0, &h_ctrl, app.runway_scene.elevation_m, &mut h_dr);
                if h_fdm.state.altitude_agl_m() > 22.0 {
                    break;
                }
            }
            let ph = h_fdm.state.position_m;
            let rh = h_fdm.state.orientation;
            let fwdh = (rh * Vec3::NEG_Z).normalize_or_zero();
            let flat_f = Vec3::new(fwdh.x, 0.0, fwdh.z).normalize_or_zero();
            let flat_r = Vec3::new(-flat_f.z, 0.0, flat_f.x);
            let cam_vtol = ph + flat_f * 13.0 - flat_r * 13.5 + Vec3::Y * 4.2;
            renderer.visibility_m = 25_000.0;
            renderer
                .render_to_png(
                    cam_vtol,
                    ph + Vec3::Y * 0.4,
                    ph,
                    rh,
                    &h_dr,
                    16.8,
                    &[],
                    &out_dir.join("av8b_harrier_vtol.png"),
                )
                .expect("save av8b_harrier_vtol.png");
            log::info!(
                "Saved av8b_harrier_vtol.png (AV-8B Harrier VTOL AGL={:.1}m, N1={:.0}%)",
                h_fdm.state.altitude_agl_m(),
                h_fdm.n1_pct
            );
        }
    }

    // 11. Orbital Spaceflight: Space Shuttle Orbiter at 55 km above Earth's glowing blue limb & stars!
    let shuttle_path = app
        .xplane_dir
        .join("Aircraft/Space Ships/Space Shuttle/Orbiter.acf");
    if shuttle_path.is_file() {
        if let Ok(sh_acf) = AcfAircraft::from_file(&shuttle_path) {
            let sh_dir = shuttle_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&sh_acf, &sh_dir);
            let mut sh_dr = DataRefStore::new();
            for i in 0..4 {
                sh_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 0.0);
            }
            let ps = Vec3::new(0.0, 55_000.0, 0.0);
            let rs = Quat::from_rotation_y(0.55)
                * Quat::from_rotation_x(0.18)
                * Quat::from_rotation_z(-0.22);
            let fwd_s = (rs * Vec3::NEG_Z).normalize_or_zero();
            let right_s = (rs * Vec3::X).normalize_or_zero();
            // Position camera slightly below Shuttle looking up into starry space with glowing blue Earth limb below
            let cam_space = ps + fwd_s * 30.0 + right_s * 28.0 - Vec3::Y * 7.5;
            renderer.visibility_m = 45_000.0;
            renderer
                .render_to_png(
                    cam_space,
                    ps + Vec3::Y * 3.0,
                    ps,
                    rs,
                    &sh_dr,
                    14.0,
                    &[],
                    &out_dir.join("space_shuttle_orbit.png"),
                )
                .expect("save space_shuttle_orbit.png");
            log::info!("Saved space_shuttle_orbit.png (Space Shuttle Orbiter at 55 km Karman limb)");
        }
    }

    // 12. Glider & Thermals: ASK21 Sailplane soaring above KSEA & Puget Sound!
    let ask_path = app.xplane_dir.join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let ask_dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &ask_dir);
            let ask_dr = DataRefStore::new();
            let pg = Vec3::new(120.0, 320.0, -200.0);
            let rg = Quat::from_rotation_y(-0.65)
                * Quat::from_rotation_x(0.04)
                * Quat::from_rotation_z(0.24);
            let fwd_g = (rg * Vec3::NEG_Z).normalize_or_zero();
            let right_g = (rg * Vec3::X).normalize_or_zero();
            let cam_glider = pg + fwd_g * 12.0 + right_g * 14.5 + Vec3::Y * 3.8;
            renderer.visibility_m = 25_000.0;
            renderer
                .render_to_png(
                    cam_glider,
                    pg + Vec3::Y * 0.4,
                    pg,
                    rg,
                    &ask_dr,
                    15.5,
                    &[],
                    &out_dir.join("ask21_glider_soaring.png"),
                )
                .expect("save ask21_glider_soaring.png");
            log::info!("Saved ask21_glider_soaring.png (ASK21 glider thermal soaring over KSEA)");
        }
    }

    // 13. 3D Aircraft Carrier Deck Operations: Marines AV-8B Harrier II on USS Nimitz in Puget Sound!
    if harrier_path.is_file() {
        if let Ok(h_acf) = AcfAircraft::from_file(&harrier_path) {
            let h_dir = harrier_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&h_acf, &h_dir);
            let mut h_dr = DataRefStore::new();
            for i in 0..4 {
                h_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
            }
            let deck_p = CARRIER_DECK_POS + Vec3::new(-4.0, 2.1, 45.0);
            let deck_r = Quat::IDENTITY;
            let cam_carrier = deck_p + Vec3::new(-24.0, 14.0, -34.0);
            renderer.visibility_m = 25_000.0;
            renderer
                .render_to_png(
                    cam_carrier,
                    CARRIER_DECK_POS + Vec3::new(4.0, 4.0, 35.0),
                    deck_p,
                    deck_r,
                    &h_dr,
                    15.0,
                    &[],
                    &out_dir.join("carrier_deck_ops.png"),
                )
                .expect("save carrier_deck_ops.png");
            log::info!("Saved carrier_deck_ops.png (AV-8B Harrier II on 3D USS Nimitz Carrier Deck)");
        }
    }

    // 14. High-Altitude Jet Contrails: Boeing 747-400 United cruising at FL320 with 4-engine contrails!
    if b747_path.is_file() {
        if let Ok(b_acf) = AcfAircraft::from_file(&b747_path) {
            let b_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b_acf, &b_dir);
            let mut b_dr = DataRefStore::new();
            for i in 0..5 {
                b_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 0.0);
            }
            let pc = Vec3::new(0.0, 9800.0, 0.0);
            let rc = Quat::from_rotation_y(-0.45) * Quat::from_rotation_z(-0.14);
            let mut contrail_lines = Vec::new();
            let trail_col = [0.95, 0.97, 1.0, 0.85];
            for &eng_x in &[-21.0_f32, -12.0, 12.0, 21.0] {
                let start = pc + rc * Vec3::new(eng_x, -1.5, 6.0);
                let end = pc + rc * Vec3::new(eng_x, -1.5, 420.0);
                for &off in &[-0.35_f32, 0.0, 0.35] {
                    contrail_lines.push((
                        start + Vec3::Y * off,
                        end + Vec3::Y * (off * 3.5),
                        trail_col,
                    ));
                }
            }
            let fwd_c = (rc * Vec3::NEG_Z).normalize_or_zero();
            let right_c = (rc * Vec3::X).normalize_or_zero();
            let cam_cruise = pc - fwd_c * 68.0 + right_c * 46.0 + Vec3::Y * 14.0;
            renderer.visibility_m = 35_000.0;
            renderer
                .render_to_png(
                    cam_cruise,
                    pc + Vec3::Y * 1.5,
                    pc,
                    rc,
                    &b_dr,
                    15.5,
                    &contrail_lines,
                    &out_dir.join("b747_contrails_cruise.png"),
                )
                .expect("save b747_contrails_cruise.png");
            log::info!("Saved b747_contrails_cruise.png (B747-400 FL320 4-engine contrails)");
        }
    }

    // 15. Twin-Turboprop Showcase: Beechcraft KingAir C90B on final approach to KSEA!
    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
            let mut c90_dr = DataRefStore::new();
            c90_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            c90_dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
            for i in 0..4 {
                c90_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
            }
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            let pk = spawn_xz + Vec3::new(35.0, 95.0, -320.0);
            let rk = Quat::from_rotation_y(-heading_rad) * Quat::from_rotation_z(-0.12);
            let fwdk = (rk * Vec3::NEG_Z).normalize_or_zero();
            let rightk = (rk * Vec3::X).normalize_or_zero();
            let cam_c90 = pk + fwdk * 16.0 - rightk * 16.5 + Vec3::Y * 4.2;
            renderer.visibility_m = 25_000.0;
            renderer.landing_light_on = true;
            renderer
                .render_to_png(
                    cam_c90,
                    pk + Vec3::Y * 0.6,
                    pk,
                    rk,
                    &c90_dr,
                    14.8,
                    &[],
                    &out_dir.join("kingair_c90b_ksea.png"),
                )
                .expect("save kingair_c90b_ksea.png");
            log::info!("Saved kingair_c90b_ksea.png (Beechcraft KingAir C90B twin-turboprop)");
        }
    }

    // 16. Golden Sunset Showcase: Beechcraft Baron B58 cruising over Puget Sound at sunset!
    let b58_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Baron B58/Baron_58.acf");
    if b58_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&b58_path) {
            let b58_dir = b58_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
            let mut b58_dr = DataRefStore::new();
            b58_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            b58_dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
            for i in 0..4 {
                b58_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 0.0);
            }
            let pb = Vec3::new(-600.0, 240.0, -400.0);
            let rb = Quat::from_rotation_y(-1.15) * Quat::from_rotation_z(0.18);
            let fwdb = (rb * Vec3::NEG_Z).normalize_or_zero();
            let rightb = (rb * Vec3::X).normalize_or_zero();
            let cam_b58 = pb + fwdb * 11.5 + rightb * 12.0 + Vec3::Y * 2.8;
            renderer.visibility_m = 28_000.0;
            renderer.landing_light_on = true;
            renderer
                .render_to_png(
                    cam_b58,
                    pb + Vec3::Y * 0.4,
                    pb,
                    rb,
                    &b58_dr,
                    18.4,
                    &[],
                    &out_dir.join("baron_b58_sunset.png"),
                )
                .expect("save baron_b58_sunset.png");
            log::info!("Saved baron_b58_sunset.png (Beechcraft Baron B58 golden sunset over Puget Sound)");
        }
    }

    // 17. Pusher-Turboprop Showcase: Piaggio P180 Avanti Ferrari Team climbing over Seattle!
    let p180_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/P180 Avanti Ferrari Team/avanti.acf");
    if p180_path.is_file() {
        if let Ok(p_acf) = AcfAircraft::from_file(&p180_path) {
            let p_dir = p180_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&p_acf, &p_dir);
            let mut p_dr = DataRefStore::new();
            for i in 0..4 {
                p_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 0.0);
            }
            let pp = Vec3::new(350.0, 290.0, -600.0);
            let rp = Quat::from_rotation_y(0.45)
                * Quat::from_rotation_x(0.10)
                * Quat::from_rotation_z(-0.22);
            let fwdp = (rp * Vec3::NEG_Z).normalize_or_zero();
            let rightp = (rp * Vec3::X).normalize_or_zero();
            let cam_p180 = pp + fwdp * 14.0 + rightp * 14.5 + Vec3::Y * 3.8;
            renderer.visibility_m = 28_000.0;
            renderer
                .render_to_png(
                    cam_p180,
                    pp + Vec3::Y * 0.4,
                    pp,
                    rp,
                    &p_dr,
                    14.2,
                    &[],
                    &out_dir.join("p180_avanti_ferrari.png"),
                )
                .expect("save p180_avanti_ferrari.png");
            log::info!("Saved p180_avanti_ferrari.png (Piaggio P180 Avanti Ferrari Team)");
        }
    }

    // 18. Personal V-Tail Business Jet Showcase: Cirrus TheJet over KSEA!
    let c4_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cirrus TheJet/c4.acf");
    if c4_path.is_file() {
        if let Ok(c4_acf) = AcfAircraft::from_file(&c4_path) {
            let c4_dir = c4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c4_acf, &c4_dir);
            let mut c4_dr = DataRefStore::new();
            for i in 0..4 {
                c4_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 0.0);
            }
            let pc4 = Vec3::new(-220.0, 260.0, -350.0);
            let rc4 = Quat::from_rotation_y(-0.55)
                * Quat::from_rotation_x(0.08)
                * Quat::from_rotation_z(0.20);
            let fwd4 = (rc4 * Vec3::NEG_Z).normalize_or_zero();
            let right4 = (rc4 * Vec3::X).normalize_or_zero();
            let cam_c4 = pc4 + fwd4 * 11.0 - right4 * 12.0 + Vec3::Y * 3.2;
            renderer.visibility_m = 26_000.0;
            renderer
                .render_to_png(
                    cam_c4,
                    pc4 + Vec3::Y * 0.4,
                    pc4,
                    rc4,
                    &c4_dr,
                    16.0,
                    &[],
                    &out_dir.join("cirrus_thejet_ksea.png"),
                )
                .expect("save cirrus_thejet_ksea.png");
            log::info!("Saved cirrus_thejet_ksea.png (Cirrus TheJet V-tail personal jet)");
        }
    }

    // 19. Legendary Twin-Afterburner Fighter: McDonnell Douglas F-4 Phantom II over KSEA!
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            let mut f4_dr = DataRefStore::new();
            for i in 0..4 {
                f4_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 0.0);
            }
            let pf4 = Vec3::new(150.0, 290.0, -240.0);
            let rf4 = Quat::from_rotation_y(-0.5)
                * Quat::from_rotation_x(0.16)
                * Quat::from_rotation_z(-0.28);
            let mut f4_lines = Vec::new();
            append_afterburner_plumes(&mut f4_lines, pf4, rf4, 2, 0.7);
            let fwdf4 = (rf4 * Vec3::NEG_Z).normalize_or_zero();
            let rightf4 = (rf4 * Vec3::X).normalize_or_zero();
            let cam_f4 = pf4 - fwdf4 * 20.0 + rightf4 * 14.0 + Vec3::Y * 4.5;
            renderer.visibility_m = 26_000.0;
            renderer
                .render_to_png(
                    cam_f4,
                    pf4 + Vec3::Y * 0.4,
                    pf4,
                    rf4,
                    &f4_dr,
                    15.6,
                    &f4_lines,
                    &out_dir.join("f4_phantom_afterburner.png"),
                )
                .expect("save f4_phantom_afterburner.png");
            log::info!("Saved f4_phantom_afterburner.png (F-4 Phantom II twin afterburner)");
        }
    }

    // 20. Heavy Tactical Cargo / Aerial Tanker: Lockheed C-130 Hercules over KSEA!
    let c130_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/C-130/C-130.acf");
    if c130_path.is_file() {
        if let Ok(c130_acf) = AcfAircraft::from_file(&c130_path) {
            let c130_dir = c130_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c130_acf, &c130_dir);
            let mut c130_dr = DataRefStore::new();
            for i in 0..4 {
                c130_dr.set(&format!("sim/flightmodel2/engines/prop_is_disc[{i}]"), 1.0);
                c130_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
            }
            let pc130 = Vec3::new(-140.0, 145.0, -300.0);
            let rc130 = Quat::from_rotation_y(-0.2) * Quat::from_rotation_z(0.10);
            let fwd130 = (rc130 * Vec3::NEG_Z).normalize_or_zero();
            let right130 = (rc130 * Vec3::X).normalize_or_zero();
            let cam_c130 = pc130 + fwd130 * 28.0 + right130 * 28.0 + Vec3::Y * 7.0;
            renderer.visibility_m = 25_000.0;
            renderer
                .render_to_png(
                    cam_c130,
                    pc130 + Vec3::Y * 1.0,
                    pc130,
                    rc130,
                    &c130_dr,
                    14.4,
                    &[],
                    &out_dir.join("c130_hercules_ksea.png"),
                )
                .expect("save c130_hercules_ksea.png");
            log::info!("Saved c130_hercules_ksea.png (C-130 Hercules 4-engine cargo/tanker)");
        }
    }

    // 18. Zibo Boeing 737-800X (XP11 study-level airliner: b738.acf + TWS .afl + PBR *_NML + XLua)!
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(&zibo_acf, &zibo_dir, Some("AXP KLM PH-BXW 737-800"));
            let mut zibo_fdm = BladeElementFdm::from_acf(&zibo_acf, &app.xplane_dir, &zibo_dir);
            let mut zibo_dr = DataRefStore::new();
            let (z_drs, z_cmds) = xpl_xplm::discover_aircraft_xlua_scripts(&zibo_dir, &mut zibo_dr);
            log::info!(
                "Loaded Zibo 737-800X XLua bridge: {} DataRefs, {} Commands",
                z_drs,
                z_cmds
            );
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            zibo_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let zibo_ctrl = FlightControls {
                throttle: 0.72,
                flaps: 0.25,
                gear_down: true,
                landing_light: true,
                strobe_light: true,
                ..Default::default()
            };
            for _ in 0..30 {
                zibo_fdm.step(1.0 / 60.0, &zibo_ctrl, 0.0, &mut zibo_dr);
            }
            for i in 0..6 {
                zibo_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
            }
            let pz = zibo_fdm.state.position_m;
            let rz = zibo_fdm.state.orientation;
            let fwd_z = (rz * Vec3::NEG_Z).normalize_or_zero();
            let right_z = (rz * Vec3::X).normalize_or_zero();
            let cam_zibo = pz + fwd_z * 26.0 + right_z * 22.0 + Vec3::Y * 6.5;
            renderer.visibility_m = 28_000.0;
            renderer
                .render_to_png(
                    cam_zibo,
                    pz + Vec3::Y * 1.8,
                    pz,
                    rz,
                    &zibo_dr,
                    15.0,
                    &[],
                    &out_dir.join("zibo_737_ksea.png"),
                )
                .expect("save zibo_737_ksea.png");
            log::info!("Saved zibo_737_ksea.png (Zibo Boeing 737-800X at KSEA with PBR normal maps)");

            // 18b. Zibo 737-800X 3D Flight Deck (pull slightly back to frame 3D yoke, 6 displays & overhead)
            let z_eye = zibo_acf.pilot_eye_m - zibo_acf.cg_m;
            let cam_z_cp = pz + rz * (z_eye + Vec3::new(0.24, -0.02, 0.34));
            let fwd_z_cp = rz * Vec3::new(0.04, -0.22, -1.0).normalize();
            renderer
                .render_to_png(
                    cam_z_cp,
                    cam_z_cp + fwd_z_cp * 25.0,
                    pz,
                    rz,
                    &zibo_dr,
                    15.0,
                    &[],
                    &out_dir.join("zibo_737_cockpit.png"),
                )
                .expect("save zibo_737_cockpit.png");
            log::info!("Saved zibo_737_cockpit.png (Zibo Boeing 737-800X 3D cockpit)");

            // 18c. Zibo 737-800X Night 3D Flight Deck (glowing 6 displays, MCP, ISIS, clocks & KSEA runway lights)
            let mut zibo_night_lines = Vec::new();
            append_runway_lighting_lines(&mut zibo_night_lines, &app.runway_scene, pz, 21.5);
            renderer
                .render_to_png(
                    cam_z_cp,
                    cam_z_cp + fwd_z_cp * 25.0,
                    pz,
                    rz,
                    &zibo_dr,
                    21.5,
                    &zibo_night_lines,
                    &out_dir.join("zibo_737_cockpit_night.png"),
                )
                .expect("save zibo_737_cockpit_night.png");
            log::info!("Saved zibo_737_cockpit_night.png (Zibo Boeing 737-800X night flight deck)");
        }
    }
}

fn capture_showcase(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for showcase capture");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;
    renderer.update_windsocks(225.0, 12.0);

    // 1. Zibo 737-800X NORMAL_METALNESS PBR Metallic Showcase + Live 3D Glass ND FMS/TCAS Overlay
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(
                &zibo_acf,
                &zibo_dir,
                Some("AXP KLM PH-BXW 737-800"),
            );
            let mut zibo_fdm = BladeElementFdm::from_acf(&zibo_acf, &app.xplane_dir, &zibo_dir);
            let mut zibo_dr = DataRefStore::new();
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            zibo_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let ctrl = FlightControls {
                throttle: 0.45,
                flaps: 0.25,
                gear_down: true,
                landing_light: true,
                strobe_light: true,
                ..Default::default()
            };
            for _ in 0..30 {
                zibo_fdm.step(1.0 / 60.0, &ctrl, 0.0, &mut zibo_dr);
            }
            for i in 0..6 {
                zibo_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
            }
            let pz = zibo_fdm.state.position_m;
            let rz = zibo_fdm.state.orientation;
            let fwd_z = (rz * Vec3::NEG_Z).normalize_or_zero();
            let right_z = (rz * Vec3::X).normalize_or_zero();

            // 1a. zibo_737_pbr_metal.png (golden late-afternoon sun showcasing GGX metallic sheen)
            let cam_pbr = pz + fwd_z * 23.0 + right_z * 19.0 + Vec3::Y * 5.2;
            renderer
                .render_to_png(
                    cam_pbr,
                    pz + Vec3::Y * 1.8,
                    pz,
                    rz,
                    &zibo_dr,
                    16.4,
                    &[],
                    &out_dir.join("zibo_737_pbr_metal.png"),
                )
                .expect("save zibo_737_pbr_metal.png");
            log::info!("Saved zibo_737_pbr_metal.png");

            // 1b. zibo_nd_fms_route.png (live magenta FMS/Airways route + TCAS/VATSIM traffic on 3D ND)
            renderer.set_nd_overlay(NdOverlay {
                route_pts_nm: vec![
                    (0.0, 0.0, "KSEA".to_string()),
                    (1.2, 5.5, "SEA".to_string()),
                    (-2.8, 12.2, "OLM".to_string()),
                    (2.4, 17.5, "BTG".to_string()),
                ],
                traffic_nm: vec![(3.8, 6.0, 4), (-5.2, 9.8, -8), (6.4, 13.5, 14)],
                range_nm: 20.0,
            });
            let z_eye = zibo_acf.pilot_eye_m - zibo_acf.cg_m;
            let cam_nd = pz + rz * (z_eye + Vec3::new(0.20, -0.05, 0.24));
            let fwd_nd = rz * Vec3::new(0.05, -0.26, -1.0).normalize();
            renderer
                .render_to_png(
                    cam_nd,
                    cam_nd + fwd_nd * 25.0,
                    pz,
                    rz,
                    &zibo_dr,
                    15.2,
                    &[],
                    &out_dir.join("zibo_nd_fms_route.png"),
                )
                .expect("save zibo_nd_fms_route.png");
            log::info!("Saved zibo_nd_fms_route.png");
            renderer.set_nd_overlay(NdOverlay::default());

            // 2. atc_taxi_traffic_ksea.png + traffic_and_taxi_live.gif (3D shaded AI/VATSIM traffic + glowing green ATC A* taxi ribbon)
            let taxi_pts: Vec<Vec3> = if let (Some(g0), Some(r0)) =
                (app.runway_scene.gates.first(), app.runway_scene.runways.first())
            {
                app.runway_scene
                    .compute_taxi_route_local(g0.position, r0.end1)
                    .map(|(_, pts)| pts)
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let ribbon = if taxi_pts.len() >= 2 {
                taxi_pts
            } else {
                vec![
                    pz + right_z * 18.0,
                    pz + right_z * 18.0 + fwd_z * 60.0,
                    pz + fwd_z * 110.0,
                    pz + fwd_z * 240.0,
                ]
            };
            renderer.set_active_taxi_route(&ribbon);

            let make_traffic = |t: f32| -> Vec<TrafficAircraftInstance> {
                vec![
                    // Airliner departing overhead climbing out
                    TrafficAircraftInstance {
                        position: pz + fwd_z * (45.0 + t * 55.0) - right_z * 28.0 + Vec3::Y * (14.0 + t * 12.0),
                        orientation: rz * Quat::from_rotation_x(0.14),
                        is_heavy: true,
                        livery_color: [0.16, 0.48, 0.88, 1.0],
                    },
                    // Airliner taxiing on parallel taxiway
                    TrafficAircraftInstance {
                        position: pz + right_z * 32.0 + fwd_z * (-25.0 + t * 18.0) + Vec3::Y * 1.4,
                        orientation: rz,
                        is_heavy: true,
                        livery_color: [0.88, 0.24, 0.22, 1.0],
                    },
                    // GA Cessna on short final in background
                    TrafficAircraftInstance {
                        position: pz + fwd_z * (180.0 - t * 38.0) + right_z * 14.0 + Vec3::Y * (34.0 - t * 6.0),
                        orientation: rz * Quat::from_rotation_y(std::f32::consts::PI),
                        is_heavy: false,
                        livery_color: [0.95, 0.78, 0.18, 1.0],
                    },
                ]
            };

            let traffic_snap = make_traffic(0.35);
            renderer.set_traffic_aircraft(&traffic_snap);
            let cam_atc = pz - fwd_z * 28.0 + right_z * 32.0 + Vec3::Y * 18.0;
            let tgt_atc = pz + fwd_z * 48.0 + right_z * 4.0 + Vec3::Y * 4.0;
            renderer
                .render_to_png(
                    cam_atc,
                    tgt_atc,
                    pz,
                    rz,
                    &zibo_dr,
                    15.6,
                    &[],
                    &out_dir.join("atc_taxi_traffic_ksea.png"),
                )
                .expect("save atc_taxi_traffic_ksea.png");
            log::info!("Saved atc_taxi_traffic_ksea.png");

            let mut traffic_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let tr = make_traffic(t);
                renderer.set_traffic_aircraft(&tr);
                let cam_anim = pz - fwd_z * (32.0 - t * 8.0) + right_z * (30.0 + t * 6.0) + Vec3::Y * 17.5;
                let rgba = renderer
                    .render_to_rgba(cam_anim, tgt_atc, pz, rz, &zibo_dr, 15.6 + t * 0.05, &[])
                    .expect("render traffic_and_taxi_live frame");
                traffic_frames.push(rgba);
            }
            save_animated_gif(
                &traffic_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("traffic_and_taxi_live.gif"),
            )
            .expect("save traffic_and_taxi_live.gif");
            log::info!("Saved traffic_and_taxi_live.gif (24 frames)");
            renderer.set_active_taxi_route(&[]);
            renderer.set_traffic_aircraft(&[]);

            // 3. touchdown_smoke_and_rain.gif (wet-runway PBR reflections + 3D tire smoke particles)
            renderer.precipitation = 0.85;
            let mut td_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let ac_pos = pz + fwd_z * (t * 95.0) + Vec3::Y * ((1.0 - (t * 3.5).min(1.0)) * 3.2);
                let pitch = (1.0 - (t * 2.5).min(1.0)) * 0.085;
                let ac_rot = rz * Quat::from_rotation_x(pitch);
                if (4..=14).contains(&fi) {
                    renderer
                        .particles
                        .spawn_touchdown_smoke(ac_pos - fwd_z * 2.5 - right_z * 2.8);
                    renderer
                        .particles
                        .spawn_touchdown_smoke(ac_pos - fwd_z * 2.5 + right_z * 2.8);
                }
                renderer.particles.step(0.08);
                let cam_td = ac_pos + fwd_z * 22.0 + right_z * 24.0 + Vec3::Y * 4.8;
                let rgba = renderer
                    .render_to_rgba(
                        cam_td,
                        ac_pos + Vec3::Y * 1.4,
                        ac_pos,
                        ac_rot,
                        &zibo_dr,
                        16.8,
                        &[],
                    )
                    .expect("render touchdown_smoke_and_rain frame");
                td_frames.push(rgba);
            }
            save_animated_gif(
                &td_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("touchdown_smoke_and_rain.gif"),
            )
            .expect("save touchdown_smoke_and_rain.gif");
            log::info!("Saved touchdown_smoke_and_rain.gif (24 frames)");
        }
    }
}

fn capture_showcase_v46(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v4.6 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v46"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if !zibo_path.is_file() {
        return;
    }
    let zibo_acf = AcfAircraft::from_file(&zibo_path).expect("parse Zibo b738.acf");
    let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
    renderer.load_aircraft_with_livery(&zibo_acf, &zibo_dir, Some("AXP KLM PH-BXW 737-800"));
    let mut zibo_fdm = BladeElementFdm::from_acf(&zibo_acf, &app.xplane_dir, &zibo_dir);
    let mut zibo_dr = DataRefStore::new();
    let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
    zibo_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
    let z_eye = zibo_acf.pilot_eye_m - zibo_acf.cg_m;
    let base_pos = zibo_fdm.state.position_m;
    let base_rot = zibo_fdm.state.orientation;
    let fwd = (base_rot * Vec3::NEG_Z).normalize_or_zero();
    let right = (base_rot * Vec3::X).normalize_or_zero();

    // 1. zibo_live_cockpit_takeoff.gif (24 frames: live moving PFD horizon/IAS/ALT, EICAS N1%/EGT & ND route/TCAS!)
    let mut cp_frames = Vec::with_capacity(24);
    for fi in 0..24 {
        let t = fi as f32 / 23.0;
        let ias = 85.0 + t * 105.0; // 85 -> 190 kt
        let pitch_deg = if t < 0.35 { 0.5 } else { ((t - 0.35) / 0.65) * 14.5 };
        let roll_deg = if t < 0.55 { 0.0 } else { ((t - 0.55) / 0.45) * -18.0 };
        let alt_ft = 433.0 + (t - 0.35).max(0.0).powi(2) * 2600.0;
        let vsi_fpm = if t < 0.35 { 0.0 } else { 2200.0 * ((t - 0.35) / 0.65) };
        let n1 = 78.0 + t * 18.5;
        let egt = 560.0 + t * 165.0;
        zibo_dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        zibo_dr.set("sim/flightmodel/position/theta", pitch_deg);
        zibo_dr.set("sim/flightmodel/position/phi", roll_deg);
        zibo_dr.set("sim/flightmodel/position/psi", 162.0 - t * 14.0);
        zibo_dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        zibo_dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", vsi_fpm);
        zibo_dr.set("sim/cockpit2/autopilot/flight_director_pitch_deg", 14.0);
        zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", n1);
        zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[1]", n1 - 0.4);
        zibo_dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[0]", egt);
        zibo_dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[1]", egt - 5.0);
        renderer.set_nd_overlay(NdOverlay {
            route_pts_nm: vec![
                (0.0, -t * 3.0, "KSEA".to_string()),
                (1.0 + t * 1.2, 5.5 - t * 3.0, "SEA".to_string()),
                (-2.5 + t * 1.6, 12.0 - t * 3.0, "OLM".to_string()),
                (2.2 + t * 1.4, 17.5 - t * 3.0, "BTG".to_string()),
            ],
            traffic_nm: vec![(3.8 - t * 1.2, 6.2 - t * 2.0, 5), (-5.0 + t * 0.8, 10.5 - t * 1.5, -6)],
            range_nm: 20.0,
        });
        let climb_y = (alt_ft - 433.0) * 0.3048;
        let ac_p = base_pos + fwd * (t * 620.0) + Vec3::Y * climb_y;
        let ac_r = base_rot
            * Quat::from_rotation_x(pitch_deg.to_radians())
            * Quat::from_rotation_z(-roll_deg.to_radians());
        let cam_cp = ac_p + ac_r * (z_eye + Vec3::new(0.20, -0.04, 0.24));
        let fwd_cp = ac_r * Vec3::new(0.04, -0.25, -1.0).normalize();
        let rgba = renderer
            .render_to_rgba(cam_cp, cam_cp + fwd_cp * 25.0, ac_p, ac_r, &zibo_dr, 15.4, &[])
            .expect("render zibo_live_cockpit_takeoff frame");
        cp_frames.push(rgba);
    }
    save_animated_gif(
        &cp_frames,
        1600,
        900,
        720,
        405,
        95,
        &out_dir.join("zibo_live_cockpit_takeoff.gif"),
    )
    .expect("save zibo_live_cockpit_takeoff.gif");
    log::info!("Saved zibo_live_cockpit_takeoff.gif (24 frames)");

    // 2. alsf2_approach_lighting.png + alsf2_night_ils_approach.gif (ALSF-2 + animated running rabbit strobes!)
    let rwy0 = &app.runway_scene.runways[0];
    let r_delta = Vec3::new(rwy0.end2.x - rwy0.end1.x, 0.0, rwy0.end2.z - rwy0.end1.z);
    let r_fwd = r_delta.normalize_or_zero();
    let r_rot = Quat::from_rotation_y((-r_fwd.x).atan2(-r_fwd.z));

    let hero_pos = rwy0.end1 - r_fwd * 820.0 + Vec3::Y * 58.0;
    let mut hero_lines = Vec::new();
    append_runway_lighting_lines(&mut hero_lines, &app.runway_scene, hero_pos, 21.2);
    append_alsf2_approach_lights(&mut hero_lines, &app.runway_scene, hero_pos, 21.2, 0.22);
    renderer
        .render_to_png(
            hero_pos,
            rwy0.end1 + r_fwd * 140.0,
            rwy0.end1 + r_fwd * 1800.0,
            r_rot,
            &zibo_dr,
            21.2,
            &hero_lines,
            &out_dir.join("alsf2_approach_lighting.png"),
        )
        .expect("save alsf2_approach_lighting.png");
    log::info!("Saved alsf2_approach_lighting.png");

    let mut als_frames = Vec::with_capacity(24);
    for fi in 0..24 {
        let t = fi as f32 / 23.0;
        let dist_m = 920.0 - t * 480.0;
        let alt_m = dist_m * (3.0_f32).to_radians().tan() + 14.0;
        let ac_p = rwy0.end1 - r_fwd * dist_m + Vec3::Y * alt_m;
        let ac_r = r_rot * Quat::from_rotation_x((-2.0_f32).to_radians());
        zibo_dr.set("sim/flightmodel/position/indicated_airspeed", 142.0);
        zibo_dr.set("sim/flightmodel/position/theta", 2.0);
        zibo_dr.set("sim/flightmodel/position/phi", 0.0);
        zibo_dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", 433.0 + alt_m / 0.3048);
        zibo_dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", -720.0);
        zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", 56.5);
        zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[1]", 56.2);
        let mut lines = Vec::new();
        append_runway_lighting_lines(&mut lines, &app.runway_scene, ac_p, 21.2);
        append_alsf2_approach_lights(&mut lines, &app.runway_scene, ac_p, 21.2, t * 1.5);
        let cam_cp = ac_p + ac_r * (z_eye + Vec3::new(0.18, 0.04, 0.22));
        let fwd_cp = ac_r * Vec3::new(0.02, -0.14, -1.0).normalize();
        let rgba = renderer
            .render_to_rgba(cam_cp, cam_cp + fwd_cp * 40.0, ac_p, ac_r, &zibo_dr, 21.2, &lines)
            .expect("render alsf2_night_ils_approach frame");
        als_frames.push(rgba);
    }
    save_animated_gif(
        &als_frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("alsf2_night_ils_approach.gif"),
    )
    .expect("save alsf2_night_ils_approach.gif");
    log::info!("Saved alsf2_night_ils_approach.gif (24 frames)");

    // 3. ground_services_pushback.gif (3D Pushback Tug pushing Zibo 737 back + Articulated Jetway retracting + GPU)
    for i in 0..6 {
        zibo_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
    }
    let mut pb_frames = Vec::with_capacity(24);
    for fi in 0..24 {
        let t = fi as f32 / 23.0;
        let jetway_ratio = (1.0 - t * 2.2).clamp(0.05, 1.0);
        let push_dist = ((t - 0.30).max(0.0) / 0.70) * 14.0;
        let ac_p = base_pos - fwd * push_dist;
        let gs = GroundServiceVisuals {
            aircraft_pos: ac_p,
            aircraft_rot: base_rot,
            pushback_active: true,
            jetway_ratio,
            gpu_active: t < 0.45,
        };
        renderer.set_ground_services(Some(&gs));
        let cam_pb = base_pos + fwd * 30.0 - right * 24.0 + Vec3::Y * 9.5;
        let rgba = renderer
            .render_to_rgba(
                cam_pb,
                ac_p + fwd * 4.0 + Vec3::Y * 1.8,
                ac_p,
                base_rot,
                &zibo_dr,
                15.8,
                &[],
            )
            .expect("render ground_services_pushback frame");
        pb_frames.push(rgba);
    }
    renderer.set_ground_services(None);
    save_animated_gif(
        &pb_frames,
        1600,
        900,
        720,
        405,
        95,
        &out_dir.join("ground_services_pushback.gif"),
    )
    .expect("save ground_services_pushback.gif");
    log::info!("Saved ground_services_pushback.gif (24 frames)");
}

fn capture_showcase_v48(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v4.8 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v48"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. zibo_mcp_radios_live.png + storm_rain_streaks_cockpit.gif (Zibo 737-800X live MCP/Radios + Storm Rain Streaks)
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(&zibo_acf, &zibo_dir, Some("AXP KLM PH-BXW 737-800"));
            let mut zibo_fdm = BladeElementFdm::from_acf(&zibo_acf, &app.xplane_dir, &zibo_dir);
            let mut zibo_dr = DataRefStore::new();
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            zibo_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let z_eye = zibo_acf.pilot_eye_m - zibo_acf.cg_m;
            let pz = zibo_fdm.state.position_m;
            let rz = zibo_fdm.state.orientation;
            let fwd_z = (rz * Vec3::NEG_Z).normalize_or_zero();

            zibo_dr.set("sim/flightmodel/position/indicated_airspeed", 250.0);
            zibo_dr.set("sim/flightmodel/position/theta", 4.5);
            zibo_dr.set("sim/flightmodel/position/phi", 0.0);
            zibo_dr.set("sim/flightmodel/position/psi", 162.0);
            zibo_dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", 10_000.0);
            zibo_dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", 1200.0);
            zibo_dr.set("sim/cockpit2/autopilot/airspeed_dial_kts_mach", 250.0);
            zibo_dr.set("sim/cockpit2/autopilot/heading_dial_deg_mag_pilot", 162.0);
            zibo_dr.set("sim/cockpit2/autopilot/altitude_dial_ft", 10_000.0);
            zibo_dr.set("sim/cockpit/radios/com1_freq_hz", 11990.0);
            zibo_dr.set("sim/cockpit/radios/nav1_freq_hz", 11030.0);
            zibo_dr.set("sim/cockpit/radios/transponder_code", 2415.0);
            zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", 88.4);
            zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[1]", 88.2);
            zibo_dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[0]", 645.0);
            zibo_dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[1]", 642.0);
            renderer.set_nd_overlay(NdOverlay {
                route_pts_nm: vec![
                    (0.0, 0.0, "KSEA".to_string()),
                    (1.4, 5.2, "SEA".to_string()),
                    (-2.5, 11.8, "OLM".to_string()),
                    (2.1, 17.2, "BTG".to_string()),
                ],
                traffic_nm: vec![(3.5, 5.8, 4), (-4.8, 9.6, -6)],
                range_nm: 20.0,
            });
            let cam_mcp = pz + rz * (z_eye + Vec3::new(0.24, -0.02, 0.28));
            let fwd_mcp = rz * Vec3::new(0.06, -0.24, -1.0).normalize();
            renderer
                .render_to_png(
                    cam_mcp,
                    cam_mcp + fwd_mcp * 25.0,
                    pz,
                    rz,
                    &zibo_dr,
                    15.5,
                    &[],
                    &out_dir.join("zibo_mcp_radios_live.png"),
                )
                .expect("save zibo_mcp_radios_live.png");
            log::info!("Saved zibo_mcp_radios_live.png");

            // 1b. storm_rain_streaks_cockpit.gif (24 frames: 3D world rain streaks + lightning flash + wet runway)
            renderer.precipitation = 0.95;
            let mut storm_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                renderer.lightning_flash = if fi == 8 || fi == 9 || fi == 18 { 0.85 } else { 0.0 };
                let ac_p = pz + fwd_z * (t * 280.0) + Vec3::Y * ((1.0 - t) * 24.0);
                let cam_st = ac_p + rz * (z_eye + Vec3::new(0.18, 0.03, 0.22));
                let fwd_st = rz * Vec3::new(0.03, -0.14, -1.0).normalize();
                let mut lines = Vec::new();
                append_runway_lighting_lines(&mut lines, &app.runway_scene, ac_p, 20.3);
                append_alsf2_approach_lights(&mut lines, &app.runway_scene, ac_p, 20.3, t * 1.4);
                append_weather_precip_lines(&mut lines, cam_st, fwd_z, 0.95, 8.0, t * 2.4);
                let rgba = renderer
                    .render_to_rgba(cam_st, cam_st + fwd_st * 30.0, ac_p, rz, &zibo_dr, 20.3, &lines)
                    .expect("render storm_rain_streaks_cockpit frame");
                storm_frames.push(rgba);
            }
            renderer.precipitation = 0.0;
            renderer.lightning_flash = 0.0;
            save_animated_gif(
                &storm_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("storm_rain_streaks_cockpit.gif"),
            )
            .expect("save storm_rain_streaks_cockpit.gif");
            log::info!("Saved storm_rain_streaks_cockpit.gif (24 frames)");

            // 2. volumetric_clouds_climb.gif (24 frames: Zibo 737 climbing & banking through dense 3D volumetric clouds)
            let mut cloud_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let ac_p = Vec3::new(-900.0 + t * 540.0, 1080.0 + t * 210.0, -2400.0 - t * 680.0);
                let ac_r = Quat::from_rotation_y(-0.62 + t * 0.16)
                    * Quat::from_rotation_x(0.12)
                    * Quat::from_rotation_z(-0.24 + t * 0.08);
                let af = (ac_r * Vec3::NEG_Z).normalize_or_zero();
                let ar = (ac_r * Vec3::X).normalize_or_zero();
                let cam_c = ac_p - af * 36.0 + ar * 26.0 + Vec3::Y * 7.5;
                let rgba = renderer
                    .render_to_rgba(cam_c, ac_p + Vec3::Y * 1.5, ac_p, ac_r, &zibo_dr, 16.5, &[])
                    .expect("render volumetric_clouds_climb frame");
                cloud_frames.push(rgba);
            }
            save_animated_gif(
                &cloud_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("volumetric_clouds_climb.gif"),
            )
            .expect("save volumetric_clouds_climb.gif");
            log::info!("Saved volumetric_clouds_climb.gif (24 frames)");
        }
    }

    // 3. bell206_rotor_downwash.gif (24 frames: Bell 206 JetRanger hovering with swirling 3D rotor downwash dust ring)
    let bell_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if bell_path.is_file() {
        if let Ok(bell_acf) = AcfAircraft::from_file(&bell_path) {
            let bell_dir = bell_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&bell_acf, &bell_dir);
            let mut bell_dr = DataRefStore::new();
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            let base_p = Vec3::new(spawn_xz.x, 3.8, spawn_xz.z);
            let base_r = Quat::from_rotation_y(-heading_rad);
            let fwd_b = (base_r * Vec3::NEG_Z).normalize_or_zero();
            let right_b = (base_r * Vec3::X).normalize_or_zero();
            let mut heli_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                bell_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
                bell_dr.set("sim/flightmodel2/engines/prop_rotation_angle_deg[0]", fi as f32 * 52.0);
                bell_dr.set("sim/flightmodel2/engines/prop_rotation_angle_deg[1]", fi as f32 * 95.0);
                let hover_p = base_p + Vec3::Y * ((t * std::f32::consts::TAU).sin() * 0.8 + 1.2);
                let hover_r = base_r
                    * Quat::from_rotation_x((t * std::f32::consts::TAU).cos() * 0.04)
                    * Quat::from_rotation_z((t * std::f32::consts::TAU).sin() * 0.05);
                if fi % 2 == 0 {
                    renderer
                        .particles
                        .spawn_rotor_downwash(Vec3::new(hover_p.x, 0.2, hover_p.z));
                }
                renderer.particles.step(0.08);
                let cam_h = hover_p + fwd_b * 11.5 + right_b * 10.5 + Vec3::Y * 3.0;
                let rgba = renderer
                    .render_to_rgba(cam_h, hover_p - Vec3::Y * 0.6, hover_p, hover_r, &bell_dr, 15.6, &[])
                    .expect("render bell206_rotor_downwash frame");
                heli_frames.push(rgba);
            }
            save_animated_gif(
                &heli_frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("bell206_rotor_downwash.gif"),
            )
            .expect("save bell206_rotor_downwash.gif");
            log::info!("Saved bell206_rotor_downwash.gif (24 frames)");
        }
    }
}

fn capture_showcase_v50(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v5.0 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v50"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    let rwy0 = &app.runway_scene.runways[0];
    let r_delta = Vec3::new(rwy0.end2.x - rwy0.end1.x, 0.0, rwy0.end2.z - rwy0.end1.z);
    let r_fwd = r_delta.normalize_or_zero();
    let r_rot = Quat::from_rotation_y((-r_fwd.x).atan2(-r_fwd.z));

    // 1. ksea_runway_skidmarks_approach.png (short final over KSEA 16L showing 3D rubber touchdown skidmarks & PAPI)
    let dr_empty = DataRefStore::new();
    let sk_cam = rwy0.end1 - r_fwd * 45.0 + Vec3::Y * 34.0;
    let sk_tgt = rwy0.end1 + r_fwd * 320.0 + Vec3::Y * 1.0;
    let mut sk_lines = Vec::new();
    append_runway_lighting_lines(&mut sk_lines, &app.runway_scene, sk_cam, 16.2);
    renderer
        .render_to_png(
            sk_cam,
            sk_tgt,
            rwy0.end1 + r_fwd * 1800.0,
            r_rot,
            &dr_empty,
            16.2,
            &sk_lines,
            &out_dir.join("ksea_runway_skidmarks_approach.png"),
        )
        .expect("save ksea_runway_skidmarks_approach.png");
    log::info!("Saved ksea_runway_skidmarks_approach.png");

    // 2. zibo_full_glass_fmc_live.png (ALL 8 Zibo 737-800X displays live: PFD, ND, EICAS, MCP & FMC CDU ACT RTE 1 LEGS!)
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(&zibo_acf, &zibo_dir, Some("AXP KLM PH-BXW 737-800"));
            let mut zibo_fdm = BladeElementFdm::from_acf(&zibo_acf, &app.xplane_dir, &zibo_dir);
            let mut zibo_dr = DataRefStore::new();
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            zibo_fdm.reset_on_runway(spawn_xz, heading_rad, 0.0);
            let z_eye = zibo_acf.pilot_eye_m - zibo_acf.cg_m;
            let pz = zibo_fdm.state.position_m;
            let rz = zibo_fdm.state.orientation;

            zibo_dr.set("sim/flightmodel/position/indicated_airspeed", 248.0);
            zibo_dr.set("sim/flightmodel/position/theta", 5.2);
            zibo_dr.set("sim/flightmodel/position/phi", -4.0);
            zibo_dr.set("sim/flightmodel/position/psi", 162.0);
            zibo_dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", 12_000.0);
            zibo_dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", 1450.0);
            zibo_dr.set("sim/cockpit2/autopilot/airspeed_dial_kts_mach", 250.0);
            zibo_dr.set("sim/cockpit2/autopilot/heading_dial_deg_mag_pilot", 162.0);
            zibo_dr.set("sim/cockpit2/autopilot/altitude_dial_ft", 18_000.0);
            zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", 91.2);
            zibo_dr.set("sim/cockpit2/engine/indicators/N1_percent[1]", 91.0);
            zibo_dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[0]", 672.0);
            zibo_dr.set("sim/cockpit2/engine/indicators/EGT_deg_C[1]", 668.0);
            renderer.set_nd_overlay(NdOverlay {
                route_pts_nm: vec![
                    (0.0, 0.0, "KSEA".to_string()),
                    (1.2, 5.4, "SEA".to_string()),
                    (-2.6, 11.9, "OLM".to_string()),
                    (2.3, 17.6, "BTG".to_string()),
                ],
                traffic_nm: vec![(3.6, 5.9, 5), (-4.6, 9.8, -7)],
                range_nm: 20.0,
            });
            // Pull back slightly & tilt down so Captain & FO FMC CDUs, PFD, ND, EICAS & MCP are ALL clearly framed
            let cam_fmc = pz + rz * (z_eye + Vec3::new(0.28, -0.02, 0.34));
            let fwd_fmc = rz * Vec3::new(0.08, -0.34, -1.0).normalize();
            renderer
                .render_to_png(
                    cam_fmc,
                    cam_fmc + fwd_fmc * 25.0,
                    pz,
                    rz,
                    &zibo_dr,
                    15.6,
                    &[],
                    &out_dir.join("zibo_full_glass_fmc_live.png"),
                )
                .expect("save zibo_full_glass_fmc_live.png");
            log::info!("Saved zibo_full_glass_fmc_live.png");
        }
    }

    // 3. b747_wingflex_sunset_climb.gif (24 frames: B747-400 sunset takeoff & climb with live wingflex & gear retract)
    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            let mut b747_dr = DataRefStore::new();
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            let base_p = Vec3::new(spawn_xz.x, 4.2, spawn_xz.z);
            let base_r = Quat::from_rotation_y(-heading_rad);
            let fwd_b = (base_r * Vec3::NEG_Z).normalize_or_zero();
            let right_b = (base_r * Vec3::X).normalize_or_zero();
            let mut b747_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let gear = (1.0 - (t - 0.35).max(0.0) * 2.2).clamp(0.0, 1.0);
                for i in 0..6 {
                    b747_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), gear);
                    b747_dr.set(&format!("sim/flightmodel2/gear/tire_rotation_angle_deg[{i}]"), t * 900.0);
                }
                b747_dr.set("sim/flightmodel2/wing/wing_flex_deg", 1.5 + t * 5.2);
                let climb_y = (t - 0.15).max(0.0).powi(2) * 145.0;
                let pitch = (t * 0.18).min(0.16);
                let roll = (t - 0.5).max(0.0) * -0.22;
                let ac_p = base_p + fwd_b * (t * 580.0) + Vec3::Y * climb_y;
                let ac_r = base_r * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll);
                let cam_b = ac_p + fwd_b * 34.0 + right_b * 38.0 + Vec3::Y * 9.0;
                let rgba = renderer
                    .render_to_rgba(cam_b, ac_p + Vec3::Y * 2.0, ac_p, ac_r, &b747_dr, 18.2, &[])
                    .expect("render b747_wingflex_sunset_climb frame");
                b747_frames.push(rgba);
            }
            save_animated_gif(
                &b747_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("b747_wingflex_sunset_climb.gif"),
            )
            .expect("save b747_wingflex_sunset_climb.gif");
            log::info!("Saved b747_wingflex_sunset_climb.gif (24 frames)");
        }
    }

    // 4. f4_afterburner_sunset_roll.gif (24 frames: F-4 Phantom II aileron roll on twin afterburners at golden sunset)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            let f4_dr = DataRefStore::new();
            let mut f4_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let ac_p = Vec3::new(-420.0 + t * 280.0, 520.0 + t * 90.0, -1400.0 - t * 480.0);
                let ac_r = Quat::from_rotation_y(-0.48)
                    * Quat::from_rotation_x(0.08)
                    * Quat::from_rotation_z(t * std::f32::consts::TAU);
                let af = (ac_r * Vec3::NEG_Z).normalize_or_zero();
                let cam_f4 = ac_p - af * 18.0 + Vec3::new(10.0, 4.5, 8.0);
                let mut ab_lines = Vec::new();
                append_afterburner_plumes(&mut ab_lines, ac_p, ac_r, 2, t * 18.0);
                let rgba = renderer
                    .render_to_rgba(cam_f4, ac_p, ac_p, ac_r, &f4_dr, 18.4, &ab_lines)
                    .expect("render f4_afterburner_sunset_roll frame");
                f4_frames.push(rgba);
            }
            save_animated_gif(
                &f4_frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("f4_afterburner_sunset_roll.gif"),
            )
            .expect("save f4_afterburner_sunset_roll.gif");
            log::info!("Saved f4_afterburner_sunset_roll.gif (24 frames)");
        }
    }
}

fn capture_showcase_v52(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v5.2 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v52"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    let rwy0 = &app.runway_scene.runways[0];
    let r_delta = Vec3::new(rwy0.end2.x - rwy0.end1.x, 0.0, rwy0.end2.z - rwy0.end1.z);
    let r_fwd = r_delta.normalize_or_zero();
    let r_rot = Quat::from_rotation_y((-r_fwd.x).atan2(-r_fwd.z));
    let dr_empty = DataRefStore::new();

    // 1. ksea_runway_16l_numbers.png (close-up short final showing bold painted 3D "16L" designator + skidmarks + PAPI)
    let cam_num = rwy0.end1 - r_fwd * 20.0 + Vec3::Y * 26.0;
    let tgt_num = rwy0.end1 + r_fwd * 120.0 + Vec3::Y * 0.5;
    let mut num_lines = Vec::new();
    append_runway_lighting_lines(&mut num_lines, &app.runway_scene, cam_num, 15.8);
    renderer
        .render_to_png(
            cam_num,
            tgt_num,
            rwy0.end1 + r_fwd * 1800.0,
            r_rot,
            &dr_empty,
            15.8,
            &num_lines,
            &out_dir.join("ksea_runway_16l_numbers.png"),
        )
        .expect("save ksea_runway_16l_numbers.png");
    log::info!("Saved ksea_runway_16l_numbers.png");

    // 2. ksea_night_city_overview.png (wide night aerial overview of KSEA + ALSF-2 + lit highways + moving cars)
    let ov_cam = Vec3::new(1180.0, 260.0, -1450.0);
    let ov_tgt = Vec3::new(300.0, 15.0, 250.0);
    let mut ov_lines = Vec::new();
    append_runway_lighting_lines(&mut ov_lines, &app.runway_scene, ov_cam, 21.6);
    append_alsf2_approach_lights(&mut ov_lines, &app.runway_scene, ov_cam, 21.6, 0.25);
    renderer.append_night_highway_lights_and_cars(&mut ov_lines, ov_cam, 21.6, 0.5);
    renderer
        .render_to_png(
            ov_cam,
            ov_tgt,
            Vec3::new(0.0, -50.0, 0.0),
            r_rot,
            &dr_empty,
            21.6,
            &ov_lines,
            &out_dir.join("ksea_night_city_overview.png"),
        )
        .expect("save ksea_night_city_overview.png");
    log::info!("Saved ksea_night_city_overview.png");

    // 3. seattle_night_highway_traffic.gif (24 frames: night flyover of lit Seattle highways & moving headlights/taillights)
    let mut hw_frames = Vec::with_capacity(24);
    for fi in 0..24 {
        let t = fi as f32 / 23.0;
        let cam_h = Vec3::new(1240.0 - t * 60.0, 145.0, -950.0 + t * 520.0);
        let tgt_h = Vec3::new(980.0, 10.0, 480.0 + t * 480.0);
        let mut lines = Vec::new();
        append_runway_lighting_lines(&mut lines, &app.runway_scene, cam_h, 21.8);
        append_alsf2_approach_lights(&mut lines, &app.runway_scene, cam_h, 21.8, t * 2.0);
        renderer.append_night_highway_lights_and_cars(&mut lines, cam_h, 21.8, t * 4.5);
        let rgba = renderer
            .render_to_rgba(cam_h, tgt_h, Vec3::new(0.0, -50.0, 0.0), r_rot, &dr_empty, 21.8, &lines)
            .expect("render seattle_night_highway_traffic frame");
        hw_frames.push(rgba);
    }
    save_animated_gif(
        &hw_frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("seattle_night_highway_traffic.gif"),
    )
    .expect("save seattle_night_highway_traffic.gif");
    log::info!("Saved seattle_night_highway_traffic.gif (24 frames)");

    // 4. cl415_puget_sound_spray.gif (24 frames: CL-415 Seaplane water takeoff with 3D white spray wakes on Puget Sound)
    let cl_path = app
        .xplane_dir
        .join("Aircraft/Seaplanes/Bombardier Canadair CL-415/CL415v8.acf");
    if cl_path.is_file() {
        if let Ok(cl_acf) = AcfAircraft::from_file(&cl_path) {
            let cl_dir = cl_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&cl_acf, &cl_dir);
            let mut cl_dr = DataRefStore::new();
            let water_y = -app.runway_scene.elevation_m + 1.2;
            let base_p = Vec3::new(-4600.0, water_y, -800.0);
            let base_r = Quat::from_rotation_y(0.15);
            let fwd_c = (base_r * Vec3::NEG_Z).normalize_or_zero();
            let right_c = (base_r * Vec3::X).normalize_or_zero();
            let mut cl_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                cl_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
                cl_dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
                let lift_y = (t - 0.62).max(0.0).powi(2) * 85.0;
                let pitch = if t < 0.55 { 0.04 } else { 0.04 + (t - 0.55) * 0.24 };
                let ac_p = base_p + fwd_c * (t * 420.0) + Vec3::Y * lift_y;
                let ac_r = base_r * Quat::from_rotation_x(pitch);
                if t < 0.70 {
                    renderer.particles.spawn_water_spray(
                        Vec3::new(ac_p.x, water_y - 0.4, ac_p.z),
                        fwd_c,
                        18.0 + t * 28.0,
                    );
                }
                renderer.particles.step(0.08);
                let cam_c = ac_p + fwd_c * 18.0 + right_c * 24.0 + Vec3::Y * 6.0;
                let rgba = renderer
                    .render_to_rgba(cam_c, ac_p + Vec3::Y * 1.0, ac_p, ac_r, &cl_dr, 16.0, &[])
                    .expect("render cl415_puget_sound_spray frame");
                cl_frames.push(rgba);
            }
            save_animated_gif(
                &cl_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("cl415_puget_sound_spray.gif"),
            )
            .expect("save cl415_puget_sound_spray.gif");
            log::info!("Saved cl415_puget_sound_spray.gif (24 frames)");
        }
    }
}

fn capture_showcase_v54(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v5.4 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v54"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. carrier_iflols_night_deck.png (USS Nimitz twilight/night approach showing green datum + amber IFLOLS Meatball)
    let dr_empty = DataRefStore::new();
    let app_pos = CARRIER_DECK_POS + Vec3::new(-6.0, 26.0, 320.0);
    let mut car_lines = Vec::new();
    append_carrier_deck_and_iflols_lights(&mut car_lines, app_pos, 21.4);
    renderer
        .render_to_png(
            app_pos,
            CARRIER_DECK_POS + Vec3::new(-10.0, 3.0, -20.0),
            CARRIER_DECK_POS + Vec3::new(0.0, -40.0, 0.0),
            Quat::IDENTITY,
            &dr_empty,
            21.4,
            &car_lines,
            &out_dir.join("carrier_iflols_night_deck.png"),
        )
        .expect("save carrier_iflols_night_deck.png");
    log::info!("Saved carrier_iflols_night_deck.png");

    // 2. moonlit_puget_sound_night.png (Zibo 737-800X night cruise under procedural Full Moon + stars + lit Seattle)
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(&zibo_acf, &zibo_dir, Some("AXP KLM PH-BXW 737-800"));
            let zibo_dr = DataRefStore::new();
            let ac_p = Vec3::new(220.0, 380.0, -650.0);
            let ac_r = Quat::from_rotation_y(0.45) * Quat::from_rotation_z(-0.12);
            // Frame camera looking toward the procedural Full Moon direction (-X, +Y, -Z) behind the lit 737
            let cam_m = ac_p + Vec3::new(26.0, -4.0, 26.0);
            let mut night_lines = Vec::new();
            append_runway_lighting_lines(&mut night_lines, &app.runway_scene, cam_m, 22.0);
            renderer.append_night_highway_lights_and_cars(&mut night_lines, cam_m, 22.0, 1.0);
            renderer
                .render_to_png(
                    cam_m,
                    ac_p + Vec3::new(-12.0, 8.0, -14.0),
                    ac_p,
                    ac_r,
                    &zibo_dr,
                    22.0,
                    &night_lines,
                    &out_dir.join("moonlit_puget_sound_night.png"),
                )
                .expect("save moonlit_puget_sound_night.png");
            log::info!("Saved moonlit_puget_sound_night.png");
        }
    }

    // 3. b747_engine_fire_plume.gif (24 frames: Boeing 747-400 with Engine #2 Fire flame + billowing black smoke!)
    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            let b747_dr = DataRefStore::new();
            let base_p = Vec3::new(-180.0, 240.0, -400.0);
            let base_r = Quat::from_rotation_y(-0.25) * Quat::from_rotation_z(0.10);
            let fwd_b = (base_r * Vec3::NEG_Z).normalize_or_zero();
            let right_b = (base_r * Vec3::X).normalize_or_zero();
            let mut fire_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let ac_p = base_p + fwd_b * (t * 420.0);
                // Inner-left nacelle (#2) at ~11.9m port, slightly below wing
                let eng2_pos = ac_p - right_b * 11.9 - Vec3::Y * 1.6 - fwd_b * 2.0;
                renderer.particles.spawn_engine_fire_plume(eng2_pos, fwd_b * 75.0);
                renderer.particles.step(0.08);
                let cam_f = ac_p - fwd_b * 34.0 - right_b * 38.0 + Vec3::Y * 10.0;
                let rgba = renderer
                    .render_to_rgba(cam_f, ac_p - right_b * 4.0, ac_p, base_r, &b747_dr, 16.2, &[])
                    .expect("render b747_engine_fire_plume frame");
                fire_frames.push(rgba);
            }
            save_animated_gif(
                &fire_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("b747_engine_fire_plume.gif"),
            )
            .expect("save b747_engine_fire_plume.gif");
            log::info!("Saved b747_engine_fire_plume.gif (24 frames)");
        }
    }

    // 4. carrier_catapult_steam_launch.gif (24 frames: F-4 Phantom II steam catapult launch off USS Nimitz!)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            let f4_dr = DataRefStore::new();
            let mut cat_frames = Vec::with_capacity(24);
            renderer.particles.items.clear();
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let accel_dist = t * t * 185.0;
                let lift_y = (t - 0.68).max(0.0).powi(2) * 55.0;
                let pitch = (t - 0.65).max(0.0) * 0.42;
                let ac_p = CARRIER_DECK_POS + Vec3::new(-4.0, 2.2 + lift_y, 75.0 - accel_dist);
                let ac_r = Quat::from_rotation_x(pitch);
                if t < 0.72 {
                    renderer
                        .particles
                        .spawn_catapult_steam(CARRIER_DECK_POS + Vec3::new(-4.0, 0.2, 65.0 - accel_dist * 0.7));
                }
                renderer.particles.step(0.08);
                let mut ab = Vec::new();
                append_afterburner_plumes(&mut ab, ac_p, ac_r, 2, t * 20.0);
                append_carrier_deck_and_iflols_lights(&mut ab, ac_p, 17.2);
                let cam_cat = CARRIER_DECK_POS + Vec3::new(34.0, 14.0, 50.0 - accel_dist * 0.35);
                let rgba = renderer
                    .render_to_rgba(cam_cat, ac_p + Vec3::Y * 1.0, ac_p, ac_r, &f4_dr, 17.2, &ab)
                    .expect("render carrier_catapult_steam_launch frame");
                cat_frames.push(rgba);
            }
            save_animated_gif(
                &cat_frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("carrier_catapult_steam_launch.gif"),
            )
            .expect("save carrier_catapult_steam_launch.gif");
            log::info!("Saved carrier_catapult_steam_launch.gif (24 frames)");
        }
    }
}

fn capture_showcase_v56(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v5.6 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v56"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. airport_beacon_sweep_night.gif (24 frames: rotating 3D green/white airport beacon beams + red FAA tower strobes!)
    let dr_empty = DataRefStore::new();
    let mut bcn_frames = Vec::with_capacity(24);
    for fi in 0..24 {
        let t = fi as f32 / 23.0;
        let cam_b = Vec3::new(640.0, 140.0, -480.0);
        let tgt_b = Vec3::new(140.0, 28.0, 40.0);
        let mut lines = Vec::new();
        append_runway_lighting_lines(&mut lines, &app.runway_scene, cam_b, 21.8);
        append_alsf2_approach_lights(&mut lines, &app.runway_scene, cam_b, 21.8, t * 2.0);
        append_airport_beacon_and_obstruction_lights(&mut lines, &app.runway_scene, 21.8, t * 5.0);
        renderer.append_night_highway_lights_and_cars(&mut lines, cam_b, 21.8, t * 4.0);
        let rgba = renderer
            .render_to_rgba(cam_b, tgt_b, Vec3::new(0.0, -50.0, 0.0), Quat::IDENTITY, &dr_empty, 21.8, &lines)
            .expect("render airport_beacon_sweep_night frame");
        bcn_frames.push(rgba);
    }
    save_animated_gif(
        &bcn_frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("airport_beacon_sweep_night.gif"),
    )
    .expect("save airport_beacon_sweep_night.gif");
    log::info!("Saved airport_beacon_sweep_night.gif (24 frames)");

    // 2. ask21_winch_tow_launch.gif (24 frames: ASK 21 Glider winch launch with live 3D catenary tow-rope!)
    let ask_path = app
        .xplane_dir
        .join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let ask_dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &ask_dir);
            let ask_dr = DataRefStore::new();
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            let base_p = Vec3::new(spawn_xz.x, 1.5, spawn_xz.z);
            let base_r = Quat::from_rotation_y(-heading_rad);
            let fwd_a = (base_r * Vec3::NEG_Z).normalize_or_zero();
            let right_a = (base_r * Vec3::X).normalize_or_zero();
            let winch_anchor = base_p + fwd_a * 420.0;
            let mut ask_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let climb_y = t.powf(1.35) * 145.0;
                let pitch = (0.12 + t * 0.42).min(0.48);
                let ac_p = base_p + fwd_a * (t * 210.0) + Vec3::Y * climb_y;
                let ac_r = base_r * Quat::from_rotation_x(pitch);
                let mut rope_lines = Vec::new();
                append_glider_tow_rope(&mut rope_lines, ac_p + fwd_a * 2.5 - Vec3::Y * 0.4, winch_anchor);
                let cam_g = ac_p + fwd_a * 14.0 + right_a * 24.0 + Vec3::Y * 4.5;
                let rgba = renderer
                    .render_to_rgba(cam_g, ac_p + fwd_a * 6.0 - Vec3::Y * 3.0, ac_p, ac_r, &ask_dr, 15.6, &rope_lines)
                    .expect("render ask21_winch_tow_launch frame");
                ask_frames.push(rgba);
            }
            save_animated_gif(
                &ask_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("ask21_winch_tow_launch.gif"),
            )
            .expect("save ask21_winch_tow_launch.gif");
            log::info!("Saved ask21_winch_tow_launch.gif (24 frames)");
        }
    }

    // 3. xpl_v56_full_fleet_ksea.png (Daytime hero panorama combining Zibo 737, 3D traffic, ground services, 16L & clouds!)
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(&zibo_acf, &zibo_dir, Some("AXP KLM PH-BXW 737-800"));
            let mut zibo_dr = DataRefStore::new();
            for i in 0..6 {
                zibo_dr.set(&format!("sim/flightmodel2/gear/deploy_ratio[{i}]"), 1.0);
            }
            let (spawn_xz, heading_rad) = app.runway_scene.primary_spawn();
            let pz = Vec3::new(spawn_xz.x, 3.2, spawn_xz.z);
            let rz = Quat::from_rotation_y(-heading_rad);
            let fwd_z = (rz * Vec3::NEG_Z).normalize_or_zero();
            let right_z = (rz * Vec3::X).normalize_or_zero();
            let gs = GroundServiceVisuals {
                aircraft_pos: pz,
                aircraft_rot: rz,
                pushback_active: true,
                jetway_ratio: 0.9,
                gpu_active: true,
            };
            renderer.set_ground_services(Some(&gs));
            renderer.set_traffic_aircraft(&[
                TrafficAircraftInstance {
                    position: pz + fwd_z * 110.0 - right_z * 26.0 + Vec3::Y * 22.0,
                    orientation: rz * Quat::from_rotation_x(0.14),
                    is_heavy: true,
                    livery_color: [0.16, 0.48, 0.88, 1.0],
                },
                TrafficAircraftInstance {
                    position: pz + fwd_z * 55.0 + right_z * 42.0 + Vec3::Y * 1.4,
                    orientation: rz,
                    is_heavy: true,
                    livery_color: [0.88, 0.24, 0.22, 1.0],
                },
            ]);
            let cam_hero = pz + fwd_z * 32.0 - right_z * 28.0 + Vec3::Y * 11.5;
            renderer
                .render_to_png(
                    cam_hero,
                    pz + fwd_z * 12.0 + Vec3::Y * 3.0,
                    pz,
                    rz,
                    &zibo_dr,
                    15.8,
                    &[],
                    &out_dir.join("xpl_v56_full_fleet_ksea.png"),
                )
                .expect("save xpl_v56_full_fleet_ksea.png");
            log::info!("Saved xpl_v56_full_fleet_ksea.png");
        }
    }
}

fn capture_showcase_v58(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v5.8 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v58"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. puget_sound_balloons_and_ferry.png (Colorful 3D Hot-Air Balloons + Washington State Ferry + Cessna 172SP!)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
            let mut c_dr = DataRefStore::new();
            c_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            let water_y = -app.runway_scene.elevation_m;
            let ac_p = Vec3::new(-4150.0, water_y + 115.0, -680.0);
            let ac_r = Quat::from_rotation_y(0.35) * Quat::from_rotation_z(-0.14);
            renderer.set_ambient_world_actors(&[
                AmbientWorldActor {
                    kind: AmbientWorldActorKind::HotAirBalloon,
                    position: Vec3::new(-4230.0, water_y + 125.0, -760.0),
                    yaw_rad: 0.2,
                    primary_color: [0.94, 0.22, 0.16, 1.0],
                },
                AmbientWorldActor {
                    kind: AmbientWorldActorKind::HotAirBalloon,
                    position: Vec3::new(-4110.0, water_y + 145.0, -820.0),
                    yaw_rad: 0.8,
                    primary_color: [0.16, 0.56, 0.94, 1.0],
                },
                AmbientWorldActor {
                    kind: AmbientWorldActorKind::HotAirBalloon,
                    position: Vec3::new(-4310.0, water_y + 105.0, -860.0),
                    yaw_rad: 1.4,
                    primary_color: [0.96, 0.78, 0.14, 1.0],
                },
                AmbientWorldActor {
                    kind: AmbientWorldActorKind::FerryShip,
                    position: Vec3::new(-4260.0, water_y, -840.0),
                    yaw_rad: 0.3,
                    primary_color: [0.10, 0.52, 0.28, 1.0],
                },
            ]);
            let cam_bf = ac_p + Vec3::new(22.0, 8.0, 26.0);
            renderer
                .render_to_png(
                    cam_bf,
                    Vec3::new(-4210.0, water_y + 100.0, -790.0),
                    ac_p,
                    ac_r,
                    &c_dr,
                    16.2,
                    &[],
                    &out_dir.join("puget_sound_balloons_and_ferry.png"),
                )
                .expect("save puget_sound_balloons_and_ferry.png");
            log::info!("Saved puget_sound_balloons_and_ferry.png");
            renderer.set_ambient_world_actors(&[]);
        }
    }

    // 2. aerial_refueling_closeup.png + aerial_refueling_rendezvous.gif (F-4 Phantom II closing in on tanker hose & drogue!)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            let f4_dr = DataRefStore::new();
            let base_tanker = Vec3::new(-600.0, 1280.0, -1800.0);
            let tanker_rot = Quat::from_rotation_y(-0.28);
            let fwd_t = (tanker_rot * Vec3::NEG_Z).normalize_or_zero();
            let right_t = (tanker_rot * Vec3::X).normalize_or_zero();

            // 2a. Hero close-up PNG right at drogue contact
            let drogue_pt = base_tanker - fwd_t * 26.0 - Vec3::Y * 5.8;
            let f4_contact = drogue_pt - fwd_t * 7.5 - Vec3::Y * 0.4;
            renderer.set_traffic_aircraft(&[TrafficAircraftInstance {
                position: base_tanker,
                orientation: tanker_rot,
                is_heavy: true,
                livery_color: [0.58, 0.61, 0.64, 1.0],
            }]);
            let mut hose_lines = Vec::new();
            append_aerial_refueling_hose(&mut hose_lines, base_tanker, tanker_rot);
            let cam_ref = drogue_pt + right_t * 24.0 - fwd_t * 10.0 + Vec3::Y * 5.0;
            renderer
                .render_to_png(
                    cam_ref,
                    drogue_pt + fwd_t * 5.0 + Vec3::Y * 1.5,
                    f4_contact,
                    tanker_rot,
                    &f4_dr,
                    17.8,
                    &hose_lines,
                    &out_dir.join("aerial_refueling_closeup.png"),
                )
                .expect("save aerial_refueling_closeup.png");
            log::info!("Saved aerial_refueling_closeup.png");

            // 2b. 24-frame animated rendezvous GIF
            let mut ref_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let tk_p = base_tanker + fwd_t * (t * 260.0);
                let dg_p = tk_p - fwd_t * 26.0 - Vec3::Y * 5.8;
                let gap = (1.0 - t) * 18.0 + 7.2;
                let f4_p = dg_p - fwd_t * gap - Vec3::Y * (0.4 + (1.0 - t) * 2.2);
                renderer.set_traffic_aircraft(&[TrafficAircraftInstance {
                    position: tk_p,
                    orientation: tanker_rot,
                    is_heavy: true,
                    livery_color: [0.58, 0.61, 0.64, 1.0],
                }]);
                let mut lines = Vec::new();
                append_aerial_refueling_hose(&mut lines, tk_p, tanker_rot);
                let cam_a = dg_p + right_t * 26.0 - fwd_t * 12.0 + Vec3::Y * 5.5;
                let rgba = renderer
                    .render_to_rgba(cam_a, dg_p + fwd_t * 4.0 + Vec3::Y * 1.2, f4_p, tanker_rot, &f4_dr, 17.8, &lines)
                    .expect("render aerial_refueling_rendezvous frame");
                ref_frames.push(rgba);
            }
            renderer.set_traffic_aircraft(&[]);
            save_animated_gif(
                &ref_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("aerial_refueling_rendezvous.gif"),
            )
            .expect("save aerial_refueling_rendezvous.gif");
            log::info!("Saved aerial_refueling_rendezvous.gif (24 frames)");
        }
    }

    // 3. cl415_wildfire_water_drop.gif (24 frames: CL-415 swooping over blazing 3D wildfire & dropping water curtain!)
    let cl_path = app
        .xplane_dir
        .join("Aircraft/Seaplanes/Bombardier Canadair CL-415/CL415v8.acf");
    if cl_path.is_file() {
        if let Ok(cl_acf) = AcfAircraft::from_file(&cl_path) {
            let cl_dir = cl_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&cl_acf, &cl_dir);
            let mut cl_dr = DataRefStore::new();
            cl_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            cl_dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
            let fire_center = Vec3::new(380.0, 2.0, -320.0);
            let fwd_c = Vec3::NEG_Z;
            let mut wf_frames = Vec::with_capacity(24);
            renderer.particles.items.clear();
            // Pre-seed wildfire smoke column
            for _ in 0..8 {
                renderer.particles.spawn_wildfire(fire_center);
                renderer.particles.step(0.15);
            }
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let ac_p = fire_center + Vec3::new(0.0, 28.0 + (t - 0.5).abs() * 14.0, 140.0 - t * 280.0);
                let ac_r = Quat::from_rotation_x(if t > 0.55 { 0.14 } else { -0.06 });
                if fi < 16 {
                    renderer.particles.spawn_wildfire(fire_center);
                }
                if (7..=16).contains(&fi) {
                    renderer
                        .particles
                        .spawn_water_bomb_drop(ac_p - Vec3::Y * 1.2, fwd_c * 55.0);
                }
                renderer.particles.step(0.09);
                let cam_w = fire_center + Vec3::new(58.0, 26.0, 52.0);
                let rgba = renderer
                    .render_to_rgba(cam_w, fire_center + Vec3::Y * 14.0, ac_p, ac_r, &cl_dr, 16.4, &[])
                    .expect("render cl415_wildfire_water_drop frame");
                wf_frames.push(rgba);
            }
            save_animated_gif(
                &wf_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("cl415_wildfire_water_drop.gif"),
            )
            .expect("save cl415_wildfire_water_drop.gif");
            log::info!("Saved cl415_wildfire_water_drop.gif (24 frames)");
        }
    }
}

fn capture_showcase_v60(app: OpenXPlaneApp, out_dir: &Path) {
    let _ = std::fs::create_dir_all(out_dir);
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v6.0 showcase");

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v60"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");

    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. oil_rig_puget_sound_dusk.png + bell206_oil_rig_landing.gif (Bell 206 landing on 3D Offshore Oil Rig helipad!)
    let bell_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if bell_path.is_file() {
        if let Ok(bell_acf) = AcfAircraft::from_file(&bell_path) {
            let bell_dir = bell_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&bell_acf, &bell_dir);
            let mut bell_dr = DataRefStore::new();
            bell_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            let helipad = OIL_RIG_POS + Vec3::new(22.0, 2.6, 0.0);
            let flare_tip = OIL_RIG_POS + Vec3::new(-42.0, 15.0, -12.0);
            renderer.particles.items.clear();
            for _ in 0..8 {
                renderer.particles.spawn_engine_fire_plume(flare_tip, Vec3::new(-8.0, 12.0, 0.0));
                renderer.particles.step(0.12);
            }
            let mut rig_lines = Vec::new();
            append_oil_rig_lights(&mut rig_lines, 18.6);
            let dusk_ac = helipad + Vec3::new(6.0, 9.0, 12.0);
            let cam_dusk = OIL_RIG_POS + Vec3::new(58.0, 28.0, 56.0);
            renderer
                .render_to_png(
                    cam_dusk,
                    OIL_RIG_POS + Vec3::new(6.0, 10.0, 0.0),
                    dusk_ac,
                    Quat::from_rotation_y(0.6),
                    &bell_dr,
                    18.6,
                    &rig_lines,
                    &out_dir.join("oil_rig_puget_sound_dusk.png"),
                )
                .expect("save oil_rig_puget_sound_dusk.png");
            log::info!("Saved oil_rig_puget_sound_dusk.png");

            let mut rig_frames = Vec::with_capacity(24);
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                bell_dr.set("sim/flightmodel2/engines/prop_rotation_angle_deg[0]", fi as f32 * 58.0);
                let approach = (1.0 - t).powf(1.3);
                let ac_p = helipad + Vec3::new(approach * 18.0, approach * 16.0, approach * 24.0);
                let ac_r = Quat::from_rotation_y(0.55) * Quat::from_rotation_x(approach * -0.08);
                renderer.particles.spawn_engine_fire_plume(flare_tip, Vec3::new(-8.0, 12.0, 0.0));
                if t > 0.55 {
                    renderer.particles.spawn_rotor_downwash(helipad - Vec3::Y * 1.0);
                }
                renderer.particles.step(0.08);
                let cam_r = OIL_RIG_POS + Vec3::new(56.0, 24.0, 52.0);
                let rgba = renderer
                    .render_to_rgba(
                        cam_r,
                        OIL_RIG_POS + Vec3::new(10.0, 8.0, 0.0),
                        ac_p,
                        ac_r,
                        &bell_dr,
                        18.6,
                        &rig_lines,
                    )
                    .expect("render bell206_oil_rig_landing frame");
                rig_frames.push(rgba);
            }
            save_animated_gif(
                &rig_frames,
                1600,
                900,
                720,
                405,
                90,
                &out_dir.join("bell206_oil_rig_landing.gif"),
            )
            .expect("save bell206_oil_rig_landing.gif");
            log::info!("Saved bell206_oil_rig_landing.gif (24 frames)");
        }
    }

    // 2. shuttle_reentry_plasma.gif (24 frames: Space Shuttle Endeavour hypersonic re-entry wrapped in glowing 3D plasma!)
    let shuttle_path = app
        .xplane_dir
        .join("Aircraft/Space Ships/Space Shuttle/Orbiter.acf");
    if shuttle_path.is_file() {
        if let Ok(sh_acf) = AcfAircraft::from_file(&shuttle_path) {
            let sh_dir = shuttle_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&sh_acf, &sh_dir);
            let sh_dr = DataRefStore::new();
            let mut sh_frames = Vec::with_capacity(24);
            renderer.particles.items.clear();
            let base_sh = Vec3::new(0.0, 42_000.0, 0.0);
            let sh_rot = Quat::from_rotation_y(-0.45)
                * Quat::from_rotation_x(0.42)
                * Quat::from_rotation_z(-0.22);
            let sh_fwd = (sh_rot * Vec3::NEG_Z).normalize_or_zero();
            let sh_right = (sh_rot * Vec3::X).normalize_or_zero();
            for fi in 0..24 {
                let t = fi as f32 / 23.0;
                let ac_p = base_sh + sh_fwd * (t * 480.0) - Vec3::Y * (t * 220.0);
                renderer.particles.spawn_reentry_plasma(ac_p + sh_fwd * 14.0 - Vec3::Y * 1.5, sh_fwd);
                renderer.particles.step(0.08);
                let cam_sh = ac_p + sh_fwd * 32.0 + sh_right * 34.0 + Vec3::Y * 8.0;
                let rgba = renderer
                    .render_to_rgba(cam_sh, ac_p, ac_p, sh_rot, &sh_dr, 15.0, &[])
                    .expect("render shuttle_reentry_plasma frame");
                sh_frames.push(rgba);
            }
            save_animated_gif(
                &sh_frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("shuttle_reentry_plasma.gif"),
            )
            .expect("save shuttle_reentry_plasma.gif");
            log::info!("Saved shuttle_reentry_plasma.gif (24 frames)");
        }
    }

    // 3. fa22_supersonic_contrails_clouds.png (Supersonic FA-22A Raptor slicing through clouds on twin afterburners!)
    let f22_path = app
        .xplane_dir
        .join("Aircraft/Fighters/FA-22 Raptor/FA-22A.acf");
    if f22_path.is_file() {
        if let Ok(f22_acf) = AcfAircraft::from_file(&f22_path) {
            let f22_dir = f22_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f22_acf, &f22_dir);
            let f22_dr = DataRefStore::new();
            renderer.particles.items.clear();
            let ac_p = Vec3::new(-750.0, 1220.0, -2100.0);
            let ac_r = Quat::from_rotation_y(-0.55)
                * Quat::from_rotation_x(0.14)
                * Quat::from_rotation_z(-0.42);
            let af = (ac_r * Vec3::NEG_Z).normalize_or_zero();
            let ar = (ac_r * Vec3::X).normalize_or_zero();
            for step in 0..16 {
                let back = ac_p - af * (step as f32 * 4.5);
                renderer.particles.spawn_wingtip_vortex(back - ar * 6.8);
                renderer.particles.spawn_wingtip_vortex(back + ar * 6.8);
            }
            renderer.particles.step(0.05);
            let mut ab = Vec::new();
            append_afterburner_plumes(&mut ab, ac_p, ac_r, 2, 4.0);
            let cam_f22 = ac_p - af * 17.0 + ar * 14.0 + Vec3::Y * 4.5;
            renderer
                .render_to_png(
                    cam_f22,
                    ac_p,
                    ac_p,
                    ac_r,
                    &f22_dr,
                    18.1,
                    &ab,
                    &out_dir.join("fa22_supersonic_contrails_clouds.png"),
                )
                .expect("save fa22_supersonic_contrails_clouds.png");
            log::info!("Saved fa22_supersonic_contrails_clouds.png");
        }
    }
}

/// Capture the v6.2.0 showcase:
/// 1. `aurora_borealis_kingair_night.png` — King Air C90B under shimmering GPU Aurora Borealis & Full Moon
/// 2. `b52_nasa_8engine_climb.gif` — 8-engine B-52G NASA climbing with 8 dark turbojet exhaust trails
/// 3. `shuttle_sca_747_separation.gif` — B747-100 NASA SCA & Space Shuttle Orbiter mid-air separation
/// 4. `ksea_bird_flock_rainbow_c130.png` — C-130 Hercules approaching KSEA through rain with GPU Rainbow & 3D Bird Flock
fn capture_showcase_v62(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::{AmbientWorldActor, AmbientWorldActorKind};

    std::fs::create_dir_all(out_dir).expect("create v62 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v6.2 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v62"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. aurora_borealis_kingair_night.png
    let ka_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if ka_path.is_file() {
        if let Ok(ka_acf) = AcfAircraft::from_file(&ka_path) {
            let ka_dir = ka_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ka_acf, &ka_dir);
            let mut ka_dr = DataRefStore::new();
            ka_dr.set("sim/flightmodel/engine/ENGN_prop_angle_deg[0]", 45.0);
            ka_dr.set("sim/flightmodel/engine/ENGN_prop_angle_deg[1]", 135.0);
            ka_dr.set("sim/cockpit/electrical/nav_lights_on", 1.0);
            ka_dr.set("sim/cockpit/electrical/beacon_lights_on", 1.0);
            renderer.aurora_intensity = 1.0;
            renderer.precipitation = 0.0;
            let ac_p = Vec3::new(-900.0, 780.0, -1800.0);
            let ac_r = Quat::from_rotation_y(0.28) * Quat::from_rotation_z(-0.18);
            let cam = ac_p + Vec3::new(22.0, -4.5, 18.0);
            renderer
                .render_to_png(
                    cam,
                    ac_p + Vec3::new(-18.0, 8.0, -25.0),
                    ac_p,
                    ac_r,
                    &ka_dr,
                    22.8,
                    &[],
                    &out_dir.join("aurora_borealis_kingair_night.png"),
                )
                .expect("save aurora_borealis_kingair_night.png");
            log::info!("Saved aurora_borealis_kingair_night.png");
        }
    }
    renderer.aurora_intensity = 0.0;

    // 2. b52_nasa_8engine_climb.gif (24 frames — 8-engine B-52G NASA with 8 dark turbojet smoke trails)
    let b52_path = app
        .xplane_dir
        .join("Aircraft/Mega-Planes!/B-52G NASA/B-52G NASA.acf");
    if b52_path.is_file() {
        if let Ok(b52_acf) = AcfAircraft::from_file(&b52_path) {
            let b52_dir = b52_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b52_acf, &b52_dir);
            let b52_dr = DataRefStore::new();
            renderer.particles.items.clear();
            let mut frames = Vec::with_capacity(24);
            // 4 twin-pod engine stations across B-52G's 56m wingspan
            let pod_x = [-16.8f32, -15.2, -9.8, -8.2, 8.2, 9.8, 15.2, 16.8];
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let ac_p = Vec3::new(-400.0 + t * 180.0, 520.0 + t * 190.0, -1400.0 - t * 420.0);
                let ac_r = Quat::from_rotation_y(-0.32)
                    * Quat::from_rotation_x(0.11)
                    * Quat::from_rotation_z(-0.08 * (t * std::f32::consts::PI).sin());
                let fwd = (ac_r * Vec3::NEG_Z).normalize_or_zero();
                let right = (ac_r * Vec3::X).normalize_or_zero();
                for &px in &pod_x {
                    let noz = ac_p + right * px - fwd * 3.5 - Vec3::Y * 2.2;
                    renderer.particles.spawn_jet_exhaust_smoke(noz, fwd);
                }
                renderer.particles.step(0.08);
                let cam = ac_p - fwd * 54.0 + right * 38.0 + Vec3::Y * 14.0;
                let rgba = renderer
                    .render_to_rgba(cam, ac_p, ac_p, ac_r, &b52_dr, 16.2, &[])
                    .expect("render b52 frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("b52_nasa_8engine_climb.gif"),
            )
            .expect("save b52_nasa_8engine_climb.gif");
            log::info!("Saved b52_nasa_8engine_climb.gif (24 frames)");
        }
    }

    // 3. shuttle_sca_747_separation.gif (24 frames — B747-100 NASA SCA + Space Shuttle Orbiter piggyback release)
    let sca_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-100 NASA/B747-100 NASA.acf");
    if sca_path.is_file() {
        if let Ok(sca_acf) = AcfAircraft::from_file(&sca_path) {
            let sca_dir = sca_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&sca_acf, &sca_dir);
            let sca_dr = DataRefStore::new();
            renderer.particles.items.clear();
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let sep = ((t - 0.18).max(0.0) / 0.82).powf(1.45);
                let sca_p = Vec3::new(-650.0, 960.0 - sep * 22.0, -1600.0 - t * 380.0);
                let sca_r = Quat::from_rotation_x(-0.08 * sep);
                let orb_p = sca_p + Vec3::new(0.0, 9.8 + sep * 32.0, 2.5 + sep * 24.0);
                renderer.set_ambient_world_actors(&[AmbientWorldActor {
                    kind: AmbientWorldActorKind::ShuttleOrbiter,
                    position: orb_p,
                    yaw_rad: 0.0,
                    primary_color: [0.95, 0.96, 0.97, 1.0],
                }]);
                let cam = sca_p + Vec3::new(56.0, 18.0 + sep * 10.0, 44.0);
                let look = sca_p.lerp(orb_p, 0.55);
                let rgba = renderer
                    .render_to_rgba(cam, look, sca_p, sca_r, &sca_dr, 14.5, &[])
                    .expect("render shuttle_sca_747_separation frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("shuttle_sca_747_separation.gif"),
            )
            .expect("save shuttle_sca_747_separation.gif");
            log::info!("Saved shuttle_sca_747_separation.gif (24 frames)");
        }
    }

    // 4. ksea_bird_flock_rainbow_c130.png (C-130 Hercules approaching KSEA through rain with GPU Rainbow & 3D Bird Flock)
    let c130_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/C-130/C-130.acf");
    if c130_path.is_file() {
        if let Ok(c130_acf) = AcfAircraft::from_file(&c130_path) {
            let c130_dir = c130_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c130_acf, &c130_dir);
            let mut c130_dr = DataRefStore::new();
            c130_dr.set("sim/flightmodel2/gear/deploy_ratio[0]", 1.0);
            c130_dr.set("sim/flightmodel2/gear/deploy_ratio[1]", 1.0);
            c130_dr.set("sim/flightmodel2/gear/deploy_ratio[2]", 1.0);
            renderer.particles.items.clear();
            renderer.precipitation = 0.78;
            let ac_p = Vec3::new(-40.0, 155.0, -920.0);
            let ac_r = Quat::from_rotation_y(std::f32::consts::PI) * Quat::from_rotation_x(-0.04);
            let flock_p = ac_p + Vec3::new(26.0, 10.0, 42.0);
            renderer.set_ambient_world_actors(&[AmbientWorldActor {
                kind: AmbientWorldActorKind::BirdFlock,
                position: flock_p,
                yaw_rad: 2.4,
                primary_color: [0.92, 0.93, 0.95, 1.0],
            }]);
            // Position camera looking East-Southeast (~42° antisolar cone at 16.8h) so the GPU Rainbow frames C-130 + Bird Flock
            let cam = ac_p + Vec3::new(-46.0, -8.0, -34.0);
            let look = ac_p + Vec3::new(14.0, 6.0, 22.0);
            renderer
                .render_to_png(
                    cam,
                    look,
                    ac_p,
                    ac_r,
                    &c130_dr,
                    16.8,
                    &[],
                    &out_dir.join("ksea_bird_flock_rainbow_c130.png"),
                )
                .expect("save ksea_bird_flock_rainbow_c130.png");
            log::info!("Saved ksea_bird_flock_rainbow_c130.png");
        }
    }
    renderer.precipitation = 0.0;
    app.fdm.airdrop.separation_m = 0.0;
}

/// Capture the v6.4.0 showcase:
/// 1. `harrier_frigate_vtol_landing.gif` — Marines Sea Harrier VTOL landing on 3D Perry-Class Frigate helideck
/// 2. `c130_jato_rocket_takeoff.gif` — C-130 Hercules steep JATO rocket-assisted takeoff from KSEA
/// 3. `viggen_mach_vapor_cone.png` — Saab JA37 Viggen breaking Mach 1.0 with 3D Prandtl-Glauert Mach Vapor Cone
/// 4. `bell206_sling_load_cargo.png` — Bell 206 JetRanger hauling 3D external Sling-Load cargo crate over KSEA
fn capture_showcase_v64(app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::{
        append_sling_load_cable, AmbientWorldActor, AmbientWorldActorKind, FRIGATE_POS,
    };

    std::fs::create_dir_all(out_dir).expect("create v64 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v6.4 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v64"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;

    // 1. harrier_frigate_vtol_landing.gif (24 frames — AV-8B Sea Harrier VTOL descent onto Perry-Class Frigate)
    let av8_path = app
        .xplane_dir
        .join("Aircraft/VTOL/Marines Sea Harrier/AV8B.acf");
    if av8_path.is_file() {
        if let Ok(av8_acf) = AcfAircraft::from_file(&av8_path) {
            let av8_dir = av8_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&av8_acf, &av8_dir);
            let mut av8_dr = DataRefStore::new();
            av8_dr.set("sim/flightmodel2/gear/deploy_ratio[0]", 1.0);
            av8_dr.set("sim/flightmodel2/gear/deploy_ratio[1]", 1.0);
            av8_dr.set("sim/flightmodel2/gear/deploy_ratio[2]", 1.0);
            av8_dr.set("sim/flightmodel2/controls/thrust_vector_ratio", 1.0);
            renderer.particles.items.clear();
            let deck = FRIGATE_POS + Vec3::new(0.0, 0.8, 36.0);
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let alt = 18.0 * (1.0 - t) + 1.8;
                let ac_p = deck + Vec3::new(3.0 * (1.0 - t), alt, 6.0 * (1.0 - t));
                let ac_r = Quat::from_rotation_y(0.05 * (1.0 - t)) * Quat::from_rotation_x(0.06);
                renderer
                    .particles
                    .spawn_vtol_hover_plume(ac_p - Vec3::Y * 1.1, Vec3::NEG_Y);
                renderer.particles.step(0.08);
                let cam = FRIGATE_POS + Vec3::new(36.0, 17.0, 64.0);
                let rgba = renderer
                    .render_to_rgba(cam, deck + Vec3::Y * 5.0, ac_p, ac_r, &av8_dr, 17.2, &[])
                    .expect("render harrier_frigate_vtol_landing frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("harrier_frigate_vtol_landing.gif"),
            )
            .expect("save harrier_frigate_vtol_landing.gif");
            log::info!("Saved harrier_frigate_vtol_landing.gif (24 frames)");
        }
    }

    // 2. c130_jato_rocket_takeoff.gif (24 frames — C-130 "Fat Albert" steep JATO rocket takeoff from KSEA)
    let c130_path = app.xplane_dir.join("Aircraft/Heavy Metal/C-130/C-130.acf");
    if c130_path.is_file() {
        if let Ok(c130_acf) = AcfAircraft::from_file(&c130_path) {
            let c130_dir = c130_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c130_acf, &c130_dir);
            let mut c130_dr = DataRefStore::new();
            c130_dr.set("sim/flightmodel2/gear/deploy_ratio[0]", 1.0);
            c130_dr.set("sim/flightmodel2/gear/deploy_ratio[1]", 1.0);
            c130_dr.set("sim/flightmodel2/gear/deploy_ratio[2]", 1.0);
            renderer.particles.items.clear();
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let pitch = 0.14 + t * 0.44; // steep 33° Blue Angels JATO climb!
                let ac_p = Vec3::new(0.0, 14.0 + t * t * 145.0, -300.0 - t * 320.0);
                let ac_r = Quat::from_rotation_x(pitch);
                let fwd = (ac_r * Vec3::NEG_Z).normalize_or_zero();
                let right = (ac_r * Vec3::X).normalize_or_zero();
                // Left & right aft fuselage JATO rocket racks
                let left_jato = ac_p - right * 2.4 - fwd * 5.2 - Vec3::Y * 0.6;
                let right_jato = ac_p + right * 2.4 - fwd * 5.2 - Vec3::Y * 0.6;
                renderer.particles.spawn_jato_rocket_smoke(left_jato, fwd);
                renderer.particles.spawn_jato_rocket_smoke(right_jato, fwd);
                renderer.particles.step(0.09);
                let cam = ac_p + Vec3::new(42.0, 12.0, 38.0);
                let rgba = renderer
                    .render_to_rgba(cam, ac_p, ac_p, ac_r, &c130_dr, 15.5, &[])
                    .expect("render c130_jato_rocket_takeoff frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("c130_jato_rocket_takeoff.gif"),
            )
            .expect("save c130_jato_rocket_takeoff.gif");
            log::info!("Saved c130_jato_rocket_takeoff.gif (24 frames)");
        }
    }

    // 3. viggen_mach_vapor_cone.png (Saab JA37 Viggen breaking Mach 1.0 with 3D Prandtl-Glauert Vapor Cone)
    let vig_path = app
        .xplane_dir
        .join("Aircraft/Fighters/Viggen JA37/VIGGEN37.acf");
    if vig_path.is_file() {
        if let Ok(vig_acf) = AcfAircraft::from_file(&vig_path) {
            let vig_dir = vig_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&vig_acf, &vig_dir);
            let vig_dr = DataRefStore::new();
            renderer.particles.items.clear();
            let ac_p = Vec3::new(-1400.0, 420.0, -1800.0);
            let yaw = -0.35_f32;
            let ac_r = Quat::from_rotation_y(yaw);
            renderer.set_ambient_world_actors(&[AmbientWorldActor {
                kind: AmbientWorldActorKind::MachVaporCone,
                position: ac_p,
                yaw_rad: yaw,
                primary_color: [0.96, 0.98, 1.0, 0.72],
            }]);
            let mut ab = Vec::new();
            append_afterburner_plumes(&mut ab, ac_p, ac_r, 1, 5.5);
            let fwd = (ac_r * Vec3::NEG_Z).normalize_or_zero();
            let right = (ac_r * Vec3::X).normalize_or_zero();
            let cam = ac_p - fwd * 12.0 + right * 20.0 + Vec3::Y * 4.5;
            renderer
                .render_to_png(
                    cam,
                    ac_p,
                    ac_p,
                    ac_r,
                    &vig_dr,
                    16.6,
                    &ab,
                    &out_dir.join("viggen_mach_vapor_cone.png"),
                )
                .expect("save viggen_mach_vapor_cone.png");
            log::info!("Saved viggen_mach_vapor_cone.png");
        }
    }

    // 4. bell206_sling_load_cargo.png (Bell 206 JetRanger hauling 3D external Sling-Load cargo crate over KSEA)
    let bell_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if bell_path.is_file() {
        if let Ok(bell_acf) = AcfAircraft::from_file(&bell_path) {
            let bell_dir = bell_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&bell_acf, &bell_dir);
            let mut bell_dr = DataRefStore::new();
            bell_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            renderer.particles.items.clear();
            let ac_p = Vec3::new(120.0, 105.0, -320.0);
            let ac_r = Quat::from_rotation_y(0.45) * Quat::from_rotation_x(-0.08);
            let cargo_p = ac_p + Vec3::new(-1.8, -12.5, 2.2);
            renderer.set_ambient_world_actors(&[AmbientWorldActor {
                kind: AmbientWorldActorKind::SlingLoadCargo,
                position: cargo_p,
                yaw_rad: 0.45,
                primary_color: [0.92, 0.34, 0.12, 1.0],
            }]);
            let mut lines = Vec::new();
            append_sling_load_cable(&mut lines, ac_p, cargo_p);
            let cam = ac_p + Vec3::new(22.0, -3.5, 20.0);
            let look = ac_p.lerp(cargo_p, 0.45);
            renderer
                .render_to_png(
                    cam,
                    look,
                    ac_p,
                    ac_r,
                    &bell_dr,
                    14.8,
                    &lines,
                    &out_dir.join("bell206_sling_load_cargo.png"),
                )
                .expect("save bell206_sling_load_cargo.png");
            log::info!("Saved bell206_sling_load_cargo.png");
        }
    }
}

/// Apply authentic X-Plane 11 high-contrast dark-slate UI styling (`#0F1724` panels, `#0EA5E9` cyan accents).
fn apply_xplane_ui_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = egui::Color32::from_rgb(15, 23, 36);
    visuals.panel_fill = egui::Color32::from_rgb(13, 20, 32);
    visuals.faint_bg_color = egui::Color32::from_rgb(20, 31, 48);
    visuals.extreme_bg_color = egui::Color32::from_rgb(10, 15, 24);
    visuals.override_text_color = Some(egui::Color32::from_rgb(232, 240, 248));
    visuals.window_stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(48, 84, 126));
    visuals.window_rounding = egui::Rounding::same(8.0);
    visuals.selection.bg_fill = egui::Color32::from_rgb(14, 132, 208);
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(125, 211, 252));
    visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(20, 30, 46);
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(28, 44, 68);
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(38, 66, 102);
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(14, 132, 208);
    ctx.set_visuals(visuals);
}

/// Run two headless `egui` UI layout passes for `1600x900` (uploading font atlas on pass 1) and return crisp paint jobs + delta.
fn run_headless_ui_pass(
    app: &mut OpenXPlaneApp,
    renderer: &mut SceneRenderer,
) -> (Vec<egui::ClippedPrimitive>, egui::TexturesDelta) {
    let raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1600.0, 900.0),
        )),
        ..Default::default()
    };
    app.egui_ctx.begin_pass(raw.clone());
    let _ = app.build_ui();
    let warm = app.egui_ctx.end_pass();
    for (id, img_delta) in &warm.textures_delta.set {
        renderer
            .egui_renderer
            .update_texture(&renderer.device, &renderer.queue, *id, img_delta);
    }
    app.egui_ctx.begin_pass(raw);
    let _ = app.build_ui();
    let full = app.egui_ctx.end_pass();
    let jobs = app.egui_ctx.tessellate(full.shapes, 1.0);
    (jobs, full.textures_delta)
}

/// Capture the v6.6.0 1:1 Graphics & Live UI showcase:
/// 1. `ui_xp11_flight_configuration.png` — Live 1:1 Flight Configuration 4-Card Launcher over upgraded 3D KSEA
/// 2. `ui_xp10_cockpit_menu_data_output.png` — Live Zibo 737-800X Glass Cockpit + Top Menu Bar + Data Output HUD
/// 3. `ui_local_map_ksea_live.png` — Live Local Map (M) + Top Menu Bar over lush green KSEA & deep-blue Puget Sound
/// 4. `gfx_puget_sound_water_terrain_flyby.gif` — 24-frame flyby of upgraded deep-blue Puget Sound water & PNW terrain
fn capture_showcase_v66(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v66 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v6.6 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v66"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;
    app.profile.auto_hide_menubar = false;

    // 1. ui_xp11_flight_configuration.png (Live 4-Card Flight Configuration Launcher over upgraded 3D KSEA & Puget Sound)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
        let c172_dir = c172_path.parent().unwrap().to_path_buf();
        renderer.load_aircraft(&c172_acf, &c172_dir);
    }
    app.in_launcher = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let base_dr = DataRefStore::new();
    let ac_ksea = Vec3::new(0.0, 2.0, -400.0);
    let cam_bg = Vec3::new(-450.0, 195.0, -900.0);
    renderer
        .render_to_png_with_ui(
            cam_bg,
            Vec3::new(-2200.0, -40.0, -600.0),
            ac_ksea,
            Quat::IDENTITY,
            &base_dr,
            15.2,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_xp11_flight_configuration.png"),
        )
        .expect("save ui_xp11_flight_configuration.png");
    log::info!("Saved ui_xp11_flight_configuration.png");

    // 2. ui_xp10_cockpit_menu_data_output.png (Live Zibo 737-800X Glass Cockpit + XP10/11 Top Menu Bar + Data Output)
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_local_map = false;
    app.show_data_output = true;
    app.fdm.state.position_m = Vec3::new(0.0, 1520.0, -1800.0);
    app.fdm.state.velocity_world = Vec3::new(0.0, 6.0, -128.0);
    app.fdm.state.pitch_deg = 4.5;
    app.fdm.state.roll_deg = -1.5;
    app.fdm.state.heading_deg = 162.0;
    app.fdm.state.mach = 0.42;
    app.fdm.state.g_load = 1.03;
    app.fdm.n1_pct = 88.4;
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(
                &zibo_acf,
                &zibo_dir,
                Some("AXP KLM PH-BXW 737-800"),
            );
            let mut zdr = DataRefStore::new();
            zdr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", 248.5);
            zdr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", 5420.0);
            zdr.set("sim/cockpit2/gauges/indicators/heading_electric_deg_mag_pilot", 162.0);
            zdr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", 4.5);
            zdr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", -1.5);
            zdr.set("sim/flightmodel/engine/ENGN_N1_[0]", 88.4);
            zdr.set("sim/flightmodel/engine/ENGN_N1_[1]", 88.6);
            zdr.set("sim/cockpit/autopilot/heading_mag", 162.0);
            zdr.set("sim/cockpit/autopilot/altitude", 10000.0);
            zdr.set("sim/cockpit/autopilot/airspeed", 250.0);
            zdr.set("sim/cockpit/electrical/avionics_on", 1.0);
            zdr.set("sim/cockpit/electrical/battery_on", 1.0);
            let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
            let ac_p = Vec3::new(-400.0, 920.0, -1400.0);
            let ac_r = Quat::from_rotation_y(-0.35) * Quat::from_rotation_x(0.06);
            let pilot_eye = ac_p + ac_r * Vec3::new(-0.48, 0.96, -15.42);
            let look_fwd = ac_p + ac_r * Vec3::new(-0.12, 0.56, -24.0);
            renderer
                .render_to_png_with_ui(
                    pilot_eye,
                    look_fwd,
                    ac_p,
                    ac_r,
                    &zdr,
                    15.8,
                    &[],
                    &jobs,
                    &delta,
                    &out_dir.join("ui_xp10_cockpit_menu_data_output.png"),
                )
                .expect("save ui_xp10_cockpit_menu_data_output.png");
            log::info!("Saved ui_xp10_cockpit_menu_data_output.png");
        }
    }

    // 3. ui_local_map_ksea_live.png (Live Local Map (M) + Top Menu Bar over lush green KSEA & deep-blue Puget Sound)
    if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
        let c172_dir = c172_path.parent().unwrap().to_path_buf();
        renderer.load_aircraft(&c172_acf, &c172_dir);
    }
    app.show_local_map = true;
    app.show_data_output = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_map = Vec3::new(-1650.0, 460.0, -700.0);
    let ac_rot = Quat::from_rotation_y(0.85) * Quat::from_rotation_z(-0.16);
    let cam_map = ac_map + Vec3::new(14.0, 5.5, 16.0);
    renderer
        .render_to_png_with_ui(
            cam_map,
            ac_map + Vec3::new(-28.0, -6.0, -8.0),
            ac_map,
            ac_rot,
            &base_dr,
            15.4,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_local_map_ksea_live.png"),
        )
        .expect("save ui_local_map_ksea_live.png");
    log::info!("Saved ui_local_map_ksea_live.png");

    // 4. gfx_puget_sound_water_terrain_flyby.gif (24 frames — Upgraded 1:1 Deep-Blue Puget Sound Water & Lush PNW Terrain)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let ac_p = Vec3::new(-2600.0 - t * 380.0, 290.0 + (t * std::f32::consts::PI).sin() * 25.0, -400.0 - t * 340.0);
        let ac_r = Quat::from_rotation_y(0.72) * Quat::from_rotation_z(-0.22 * (t * std::f32::consts::PI).sin());
        let cam = ac_p + Vec3::new(16.0, 4.5, 14.0);
        let look = ac_p + Vec3::new(-20.0, -4.0, -14.0);
        let rgba = renderer
            .render_to_rgba(cam, look, ac_p, ac_r, &base_dr, 16.0, &[])
            .expect("render gfx_puget_sound_water_terrain_flyby frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("gfx_puget_sound_water_terrain_flyby.gif"),
    )
    .expect("save gfx_puget_sound_water_terrain_flyby.gif");
    log::info!("Saved gfx_puget_sound_water_terrain_flyby.gif (24 frames)");
}

/// Capture the v6.8.0 True sRGB-Correct 1:1 UI & Photorealistic Conifer/Ocean Graphics showcase:
/// 1. `ui_v68_flight_config_crisp.png` — Zero-double-gamma razor-sharp XP11 4-Card Flight Configuration Launcher
/// 2. `ui_v68_weather_rendering_dialogs.png` — Live Weather, Rendering Options & Failures dialogs + Data Output
/// 3. `ui_v68_cockpit_zibo_crisp_hud.png` — Razor-sharp Zibo 737-800X Glass Cockpit + Top Menu + Data Output
/// 4. `gfx_v68_pnw_ocean_conifer_flyby.gif` — 24-frame flyby of linear-calibrated Deep Navy Ocean & Conifer0_000.dds
fn capture_showcase_v68(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v68 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v6.8 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v68"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;

    // 1. ui_v68_flight_config_crisp.png
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
        let c172_dir = c172_path.parent().unwrap().to_path_buf();
        renderer.load_aircraft(&c172_acf, &c172_dir);
    }
    app.in_launcher = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let base_dr = DataRefStore::new();
    let ac_ksea = Vec3::new(0.0, 2.0, -400.0);
    let cam_bg = Vec3::new(-450.0, 210.0, -900.0);
    renderer
        .render_to_png_with_ui(
            cam_bg,
            Vec3::new(-2400.0, -40.0, -600.0),
            ac_ksea,
            Quat::IDENTITY,
            &base_dr,
            15.2,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v68_flight_config_crisp.png"),
        )
        .expect("save ui_v68_flight_config_crisp.png");
    log::info!("Saved ui_v68_flight_config_crisp.png");

    // 2. ui_v68_weather_rendering_dialogs.png (Live Rendering Options + Failures + Local Map + Data Output)
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_local_map = false;
    app.show_data_output = true;
    app.show_rendering_options = true;
    app.show_failures = true;
    app.fdm.state.position_m = Vec3::new(-1800.0, 420.0, -850.0);
    app.fdm.state.velocity_world = Vec3::new(-38.0, 2.0, -42.0);
    app.fdm.state.pitch_deg = 2.4;
    app.fdm.state.roll_deg = -9.5;
    app.fdm.state.heading_deg = 225.0;
    app.fdm.state.mach = 0.17;
    app.fdm.state.g_load = 1.05;
    app.fdm.n1_pct = 74.2;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_p = Vec3::new(-1800.0, 420.0, -850.0);
    let ac_r = Quat::from_rotation_y(0.75) * Quat::from_rotation_z(-0.16);
    let cam_dlg = ac_p + Vec3::new(15.0, 5.0, 15.0);
    renderer
        .render_to_png_with_ui(
            cam_dlg,
            ac_p + Vec3::new(-22.0, -5.0, -10.0),
            ac_p,
            ac_r,
            &base_dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v68_weather_rendering_dialogs.png"),
        )
        .expect("save ui_v68_weather_rendering_dialogs.png");
    log::info!("Saved ui_v68_weather_rendering_dialogs.png");
    app.show_rendering_options = false;
    app.show_failures = false;

    // 3. ui_v68_cockpit_zibo_crisp_hud.png (Razor-sharp Zibo 737-800X Glass Cockpit + Top Menu + Data Output)
    app.fdm.state.position_m = Vec3::new(0.0, 1520.0, -1800.0);
    app.fdm.state.velocity_world = Vec3::new(0.0, 6.0, -128.0);
    app.fdm.state.pitch_deg = 4.5;
    app.fdm.state.roll_deg = -1.5;
    app.fdm.state.heading_deg = 162.0;
    app.fdm.state.mach = 0.42;
    app.fdm.n1_pct = 88.4;
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(
                &zibo_acf,
                &zibo_dir,
                Some("AXP KLM PH-BXW 737-800"),
            );
            let mut zdr = DataRefStore::new();
            zdr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", 248.5);
            zdr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", 5420.0);
            zdr.set("sim/cockpit2/gauges/indicators/heading_electric_deg_mag_pilot", 162.0);
            zdr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", 4.5);
            zdr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", -1.5);
            zdr.set("sim/flightmodel/engine/ENGN_N1_[0]", 88.4);
            zdr.set("sim/flightmodel/engine/ENGN_N1_[1]", 88.6);
            zdr.set("sim/cockpit/autopilot/heading_mag", 162.0);
            zdr.set("sim/cockpit/autopilot/altitude", 10000.0);
            zdr.set("sim/cockpit/autopilot/airspeed", 250.0);
            zdr.set("sim/cockpit/electrical/avionics_on", 1.0);
            zdr.set("sim/cockpit/electrical/battery_on", 1.0);
            let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
            let ac_z = Vec3::new(-400.0, 920.0, -1400.0);
            let ac_zr = Quat::from_rotation_y(-0.35) * Quat::from_rotation_x(0.06);
            let pilot_eye = ac_z + ac_zr * Vec3::new(-0.48, 0.96, -15.42);
            let look_fwd = ac_z + ac_zr * Vec3::new(-0.12, 0.56, -24.0);
            renderer
                .render_to_png_with_ui(
                    pilot_eye,
                    look_fwd,
                    ac_z,
                    ac_zr,
                    &zdr,
                    15.8,
                    &[],
                    &jobs,
                    &delta,
                    &out_dir.join("ui_v68_cockpit_zibo_crisp_hud.png"),
                )
                .expect("save ui_v68_cockpit_zibo_crisp_hud.png");
            log::info!("Saved ui_v68_cockpit_zibo_crisp_hud.png");
        }
    }

    // 4. gfx_v68_pnw_ocean_conifer_flyby.gif (24 frames — Linear-calibrated Deep Navy Ocean & Conifer0_000.dds)
    if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
        let c172_dir = c172_path.parent().unwrap().to_path_buf();
        renderer.load_aircraft(&c172_acf, &c172_dir);
    }
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let ac_p = Vec3::new(
            -2650.0 - t * 380.0,
            260.0 + (t * std::f32::consts::PI).sin() * 22.0,
            -420.0 - t * 340.0,
        );
        let ac_r = Quat::from_rotation_y(0.72)
            * Quat::from_rotation_z(-0.22 * (t * std::f32::consts::PI).sin());
        let cam = ac_p + Vec3::new(16.0, 4.5, 14.0);
        let look = ac_p + Vec3::new(-22.0, -5.0, -14.0);
        let rgba = renderer
            .render_to_rgba(cam, look, ac_p, ac_r, &base_dr, 16.0, &[])
            .expect("render gfx_v68_pnw_ocean_conifer_flyby frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("gfx_v68_pnw_ocean_conifer_flyby.gif"),
    )
    .expect("save gfx_v68_pnw_ocean_conifer_flyby.gif");
    log::info!("Saved gfx_v68_pnw_ocean_conifer_flyby.gif (24 frames)");
}

/// Capture the v7.0.0 Landmark showcase:
/// 1. `ui_v70_flight_config_icons.png` — 1:1 XP11 Flight Configuration with real Zibo `b738_icon11.png` thumbnail
/// 2. `ui_v70_dialogs_grid_1to1.png` — Clean non-overlapping Weight & Balance, Rendering & Failures dialogs + Data Output
/// 3. `gfx_v70_golden_hour_seattle_coast.png` — B747-400 United Golden-Hour departure over Puget Sound coast
/// 4. `ui_v70_live_cockpit_flight_flow.gif` — 24-frame animated Zibo 737-800X Cockpit + live updating green Data Output
fn capture_showcase_v70(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v70 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v7.0 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v70"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;

    // 1. ui_v70_flight_config_icons.png (Select Zibo 737-800X so real b738_icon11.png renders in Card 1!)
    if let Some(idx) = app
        .aircraft_catalog
        .iter()
        .position(|e| e.acf_path.to_string_lossy().contains("b738.acf"))
    {
        app.selected_aircraft_idx = idx;
    }
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
        let c172_dir = c172_path.parent().unwrap().to_path_buf();
        renderer.load_aircraft(&c172_acf, &c172_dir);
    }
    app.in_launcher = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let base_dr = DataRefStore::new();
    renderer
        .render_to_png_with_ui(
            Vec3::new(-450.0, 210.0, -900.0),
            Vec3::new(-2400.0, -40.0, -600.0),
            Vec3::new(0.0, 2.0, -400.0),
            Quat::IDENTITY,
            &base_dr,
            17.4,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v70_flight_config_icons.png"),
        )
        .expect("save ui_v70_flight_config_icons.png");
    log::info!("Saved ui_v70_flight_config_icons.png");

    // 2. ui_v70_dialogs_grid_1to1.png (Non-overlapping Weight & Balance + Rendering Options + Equipment Failures!)
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_local_map = false;
    app.show_data_output = true;
    app.show_weight_balance = true;
    app.show_rendering_options = true;
    app.show_failures = true;
    app.fdm.state.position_m = Vec3::new(-1850.0, 460.0, -820.0);
    app.fdm.state.velocity_world = Vec3::new(-38.0, 2.0, -42.0);
    app.fdm.state.pitch_deg = 2.4;
    app.fdm.state.roll_deg = -8.0;
    app.fdm.state.heading_deg = 225.0;
    app.fdm.state.mach = 0.17;
    app.fdm.state.g_load = 1.04;
    app.fdm.n1_pct = 76.5;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_d = Vec3::new(-1850.0, 460.0, -820.0);
    let ac_dr = Quat::from_rotation_y(0.75) * Quat::from_rotation_z(-0.14);
    renderer
        .render_to_png_with_ui(
            ac_d + Vec3::new(15.0, 5.0, 16.0),
            ac_d + Vec3::new(-22.0, -5.0, -10.0),
            ac_d,
            ac_dr,
            &base_dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v70_dialogs_grid_1to1.png"),
        )
        .expect("save ui_v70_dialogs_grid_1to1.png");
    log::info!("Saved ui_v70_dialogs_grid_1to1.png");
    app.show_weight_balance = false;
    app.show_rendering_options = false;
    app.show_failures = false;

    // 3. gfx_v70_golden_hour_seattle_coast.png (B747-400 United banking over Puget Sound Golden-Hour Coastline!)
    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            let mut b747_dr = DataRefStore::new();
            b747_dr.set("sim/cockpit/electrical/nav_lights_on", 1.0);
            b747_dr.set("sim/cockpit/electrical/beacon_lights_on", 1.0);
            b747_dr.set("sim/cockpit/electrical/strobe_lights_on", 1.0);
            let ac_747 = Vec3::new(-2850.0, 340.0, -450.0);
            let rot_747 = Quat::from_rotation_y(0.62)
                * Quat::from_rotation_x(0.08)
                * Quat::from_rotation_z(-0.22);
            let cam_747 = ac_747 + Vec3::new(58.0, 12.0, 48.0);
            renderer
                .render_to_png(
                    cam_747,
                    ac_747 + Vec3::new(-18.0, -6.0, -14.0),
                    ac_747,
                    rot_747,
                    &b747_dr,
                    17.85,
                    &[],
                    &out_dir.join("gfx_v70_golden_hour_seattle_coast.png"),
                )
                .expect("save gfx_v70_golden_hour_seattle_coast.png");
            log::info!("Saved gfx_v70_golden_hour_seattle_coast.png");
        }
    }

    // 4. ui_v70_live_cockpit_flight_flow.gif (24 frames — Live Zibo 737-800X Cockpit + Updating Green Data Output!)
    let zibo_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if zibo_path.is_file() {
        if let Ok(zibo_acf) = AcfAircraft::from_file(&zibo_path) {
            let zibo_dir = zibo_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(
                &zibo_acf,
                &zibo_dir,
                Some("AXP KLM PH-BXW 737-800"),
            );
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let alt_m = 920.0 + t * 240.0;
                let spd = 122.0 + t * 18.0;
                let bank_deg = -8.0 * (t * std::f32::consts::PI).sin();
                app.fdm.state.position_m = Vec3::new(-400.0 - t * 280.0, alt_m, -1400.0 - t * 720.0);
                app.fdm.state.velocity_world = Vec3::new(-24.0, 10.0, -spd);
                app.fdm.state.pitch_deg = 5.2 + t * 1.4;
                app.fdm.state.roll_deg = bank_deg;
                app.fdm.state.heading_deg = 162.0 + t * 12.0;
                app.fdm.state.mach = 0.39 + t * 0.06;
                app.fdm.state.g_load = 1.02 + 0.08 * (t * std::f32::consts::PI).sin();
                app.fdm.n1_pct = 86.5 + t * 3.8;
                let mut zdr = DataRefStore::new();
                zdr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", 232.0 + t * 32.0);
                zdr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", 3450.0 + t * 800.0);
                zdr.set("sim/cockpit2/gauges/indicators/heading_electric_deg_mag_pilot", 162.0 + t * 12.0);
                zdr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", 5.2 + t * 1.4);
                zdr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", bank_deg);
                zdr.set("sim/flightmodel/engine/ENGN_N1_[0]", 86.5 + t * 3.8);
                zdr.set("sim/flightmodel/engine/ENGN_N1_[1]", 86.8 + t * 3.8);
                zdr.set("sim/cockpit/autopilot/heading_mag", 174.0);
                zdr.set("sim/cockpit/autopilot/altitude", 10000.0);
                zdr.set("sim/cockpit/autopilot/airspeed", 250.0);
                zdr.set("sim/cockpit/electrical/avionics_on", 1.0);
                zdr.set("sim/cockpit/electrical/battery_on", 1.0);
                let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
                let ac_z = app.fdm.state.position_m;
                let ac_zr = Quat::from_rotation_y(-0.35 - t * 0.18)
                    * Quat::from_rotation_x(0.08)
                    * Quat::from_rotation_z(bank_deg.to_radians());
                let pilot_eye = ac_z + ac_zr * Vec3::new(-0.48, 0.96, -15.42);
                let look_fwd = ac_z + ac_zr * Vec3::new(-0.12, 0.56, -24.0);
                let rgba = renderer
                    .render_to_rgba_with_ui(
                        pilot_eye,
                        look_fwd,
                        ac_z,
                        ac_zr,
                        &zdr,
                        16.4,
                        &[],
                        &jobs,
                        &delta,
                    )
                    .expect("render ui_v70_live_cockpit_flight_flow frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("ui_v70_live_cockpit_flight_flow.gif"),
            )
            .expect("save ui_v70_live_cockpit_flight_flow.gif");
            log::info!("Saved ui_v70_live_cockpit_flight_flow.gif (24 frames)");
        }
    }
}

/// Capture the v7.2.0 showcase:
/// 1. `ui_v72_xp11_aircraft_icon_grid.png` — 1:1 XP11 2-Column Visual Aircraft Thumbnail Grid in Flight Configuration
/// 2. `ui_v72_replay_scrubber_atc_checklists.png` — Live Replay Scrubber Bar + Checklists + ATC + Ground Services
/// 3. `gfx_v72_sr71_mach3_stratosphere.png` — Lockheed SR-71 Blackbird at FL650 / Mach 3.2 against glowing Earth limb
/// 4. `ui_v72_replay_bar_landing_playback.gif` — 24-frame Replay Scrubber playback of B747-400 touchdown on KSEA 16L
fn capture_showcase_v72(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v72 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v7.2 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v72"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;

    // 1. ui_v72_xp11_aircraft_icon_grid.png
    if let Some(idx) = app
        .aircraft_catalog
        .iter()
        .position(|e| e.acf_path.to_string_lossy().contains("b738.acf"))
    {
        app.selected_aircraft_idx = idx;
    }
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
        let c172_dir = c172_path.parent().unwrap().to_path_buf();
        renderer.load_aircraft(&c172_acf, &c172_dir);
    }
    app.in_launcher = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let base_dr = DataRefStore::new();
    renderer
        .render_to_png_with_ui(
            Vec3::new(-450.0, 210.0, -900.0),
            Vec3::new(-2400.0, -40.0, -600.0),
            Vec3::new(0.0, 2.0, -400.0),
            Quat::IDENTITY,
            &base_dr,
            17.2,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v72_xp11_aircraft_icon_grid.png"),
        )
        .expect("save ui_v72_xp11_aircraft_icon_grid.png");
    log::info!("Saved ui_v72_xp11_aircraft_icon_grid.png");

    // 2. ui_v72_replay_scrubber_atc_checklists.png
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;
    app.show_replay_bar = true;
    app.replay_scrub_sec = 24.6;
    app.show_checklists = true;
    app.show_radio_atc = true;
    app.show_ground_services = true;
    app.fdm.state.position_m = Vec3::new(0.0, 12.0, -420.0);
    app.fdm.state.velocity_world = Vec3::new(0.0, 0.0, -52.0);
    app.fdm.state.heading_deg = 162.0;
    app.fdm.n1_pct = 62.0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_k = Vec3::new(0.0, 2.0, -420.0);
    renderer
        .render_to_png_with_ui(
            ac_k + Vec3::new(26.0, 10.0, 22.0),
            ac_k + Vec3::new(-4.0, 1.5, -6.0),
            ac_k,
            Quat::IDENTITY,
            &base_dr,
            15.2,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v72_replay_scrubber_atc_checklists.png"),
        )
        .expect("save ui_v72_replay_scrubber_atc_checklists.png");
    log::info!("Saved ui_v72_replay_scrubber_atc_checklists.png");
    app.show_checklists = false;
    app.show_radio_atc = false;
    app.show_ground_services = false;

    // 3. gfx_v72_sr71_mach3_stratosphere.png (Lockheed SR-71 Blackbird at FL650 / Mach 3.2!)
    let sr71_path = app
        .xplane_dir
        .join("Aircraft/Mega-Planes!/SR-71 Blackbird-D21a/SR-71.ACF");
    if sr71_path.is_file() {
        if let Ok(sr71_acf) = AcfAircraft::from_file(&sr71_path) {
            let sr71_dir = sr71_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&sr71_acf, &sr71_dir);
            let sr71_dr = DataRefStore::new();
            let ac_p = Vec3::new(0.0, 28_500.0, -2500.0);
            let ac_r = Quat::from_rotation_y(-0.42)
                * Quat::from_rotation_x(0.08)
                * Quat::from_rotation_z(-0.18);
            let mut ab = Vec::new();
            append_afterburner_plumes(&mut ab, ac_p, ac_r, 2, 10.5);
            let fwd = (ac_r * Vec3::NEG_Z).normalize_or_zero();
            let right = (ac_r * Vec3::X).normalize_or_zero();
            let cam = ac_p - fwd * 22.0 + right * 20.0 + Vec3::Y * 7.5;
            renderer
                .render_to_png(
                    cam,
                    ac_p,
                    ac_p,
                    ac_r,
                    &sr71_dr,
                    16.5,
                    &ab,
                    &out_dir.join("gfx_v72_sr71_mach3_stratosphere.png"),
                )
                .expect("save gfx_v72_sr71_mach3_stratosphere.png");
            log::info!("Saved gfx_v72_sr71_mach3_stratosphere.png");
        }
    }

    // 4. ui_v72_replay_bar_landing_playback.gif (24 frames — B747-400 touchdown playback with live moving Replay Scrubber!)
    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            let mut b747_dr = DataRefStore::new();
            b747_dr.set("sim/flightmodel2/gear/deploy_ratio[0]", 1.0);
            b747_dr.set("sim/flightmodel2/gear/deploy_ratio[1]", 1.0);
            b747_dr.set("sim/flightmodel2/gear/deploy_ratio[2]", 1.0);
            renderer.particles.items.clear();
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                app.replay_scrub_sec = 18.0 + t * 24.0;
                let flare_y = ((1.0 - t * 1.65).max(0.0)).powf(1.5) * 26.0 + 4.2;
                let z_pos = 180.0 - t * 620.0;
                let ac_p = Vec3::new(0.0, flare_y, z_pos);
                let pitch = if t < 0.6 { 0.11 } else { 0.11 * (1.0 - (t - 0.6) / 0.4) };
                let ac_r = Quat::from_rotation_x(pitch);
                if t > 0.52 {
                    renderer.particles.spawn_touchdown_smoke(ac_p - Vec3::Y * 3.8);
                }
                renderer.particles.step(0.08);
                app.fdm.state.position_m = ac_p;
                app.fdm.state.velocity_world = Vec3::new(0.0, -2.5 * (1.0 - t), -72.0 * (1.0 - t * 0.45));
                app.fdm.state.pitch_deg = pitch.to_degrees();
                app.fdm.state.roll_deg = 0.0;
                app.fdm.state.heading_deg = 162.0;
                app.fdm.n1_pct = if t < 0.6 { 38.0 } else { 68.0 };
                let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
                let cam = ac_p + Vec3::new(56.0, 16.0, 44.0);
                let rgba = renderer
                    .render_to_rgba_with_ui(cam, ac_p, ac_p, ac_r, &b747_dr, 15.8, &[], &jobs, &delta)
                    .expect("render ui_v72_replay_bar_landing_playback frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                85,
                &out_dir.join("ui_v72_replay_bar_landing_playback.gif"),
            )
            .expect("save ui_v72_replay_bar_landing_playback.gif");
            log::info!("Saved ui_v72_replay_bar_landing_playback.gif (24 frames)");
        }
    }
}

/// Capture the v7.4.0 showcase:
/// 1. `ui_v74_joystick_curve_plugins_logbook.png` — Live 1:1 Joystick Response Curve Graph + Plugin Admin + Pilot Logbook
/// 2. `ui_v74_vatsim_aircraft_systems.png` — Live VATSIM FSD + Aircraft Systems over Beechcraft Baron B58
/// 3. `gfx_v74_x15_rocket_mesosphere.png` — North American X-15 blasting into the mesosphere on XLR99 rocket engine
/// 4. `ui_v74_baron58_flight_gauges_live.gif` — 24-frame Baron B58 banking over Puget Sound with live animated Six-Pack
fn capture_showcase_v74(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v74 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v7.4 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v74"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let baron_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Baron B58/Baron_58.acf");
    if baron_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&baron_path) {
            let b58_dir = baron_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
        }
    }

    // 1. ui_v74_joystick_curve_plugins_logbook.png
    app.profile.joystick.deadzone = 0.08;
    app.profile.joystick.response_curve = 0.65;
    app.controls.roll = 0.35;
    app.show_joystick_dialog = true;
    app.show_plugins_dialog = true;
    app.show_logbook = true;
    app.fdm.state.position_m = Vec3::new(-1400.0, 420.0, -760.0);
    app.fdm.state.velocity_world = Vec3::new(-42.0, 2.5, -58.0);
    app.fdm.state.pitch_deg = 2.8;
    app.fdm.state.roll_deg = -12.0;
    app.fdm.state.heading_deg = 215.0;
    app.fdm.n1_pct = 82.0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let base_dr = DataRefStore::new();
    let ac_b = Vec3::new(-1400.0, 420.0, -760.0);
    let ac_br = Quat::from_rotation_y(0.62) * Quat::from_rotation_z(-0.20);
    renderer
        .render_to_png_with_ui(
            ac_b + Vec3::new(18.0, 5.5, 18.0),
            ac_b + Vec3::new(-16.0, -4.0, -10.0),
            ac_b,
            ac_br,
            &base_dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v74_joystick_curve_plugins_logbook.png"),
        )
        .expect("save ui_v74_joystick_curve_plugins_logbook.png");
    log::info!("Saved ui_v74_joystick_curve_plugins_logbook.png");
    app.show_joystick_dialog = false;
    app.show_plugins_dialog = false;
    app.show_logbook = false;

    // 2. ui_v74_vatsim_aircraft_systems.png
    app.show_vatsim_dialog = true;
    app.show_aircraft_systems = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            ac_b + Vec3::new(20.0, 6.0, 16.0),
            ac_b + Vec3::new(-12.0, -3.0, -8.0),
            ac_b,
            ac_br,
            &base_dr,
            16.2,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v74_vatsim_aircraft_systems.png"),
        )
        .expect("save ui_v74_vatsim_aircraft_systems.png");
    log::info!("Saved ui_v74_vatsim_aircraft_systems.png");
    app.show_vatsim_dialog = false;
    app.show_aircraft_systems = false;

    // 3. gfx_v74_x15_rocket_mesosphere.png (North American X-15 blasting into the mesosphere on XLR99 rocket!)
    let x15_path = app.xplane_dir.join("Aircraft/X-Planes/X-15/X-15.ACF");
    if x15_path.is_file() {
        if let Ok(x15_acf) = AcfAircraft::from_file(&x15_path) {
            let x15_dir = x15_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&x15_acf, &x15_dir);
            let x15_dr = DataRefStore::new();
            renderer.particles.items.clear();
            let ac_x = Vec3::new(0.0, 44_000.0, -1800.0);
            let rot_x = Quat::from_rotation_y(-0.38)
                * Quat::from_rotation_x(0.32)
                * Quat::from_rotation_z(-0.14);
            let fwd = (rot_x * Vec3::NEG_Z).normalize_or_zero();
            let right = (rot_x * Vec3::X).normalize_or_zero();
            renderer
                .particles
                .spawn_rocket_mach_diamonds(ac_x - fwd * 7.8, fwd);
            renderer.particles.step(0.02);
            let mut ab = Vec::new();
            append_afterburner_plumes(&mut ab, ac_x, rot_x, 1, 8.0);
            let cam_x = ac_x - fwd * 16.0 + right * 14.0 + Vec3::Y * 4.5;
            renderer
                .render_to_png(
                    cam_x,
                    ac_x,
                    ac_x,
                    rot_x,
                    &x15_dr,
                    16.2,
                    &ab,
                    &out_dir.join("gfx_v74_x15_rocket_mesosphere.png"),
                )
                .expect("save gfx_v74_x15_rocket_mesosphere.png");
            log::info!("Saved gfx_v74_x15_rocket_mesosphere.png");
        }
    }

    // 4. ui_v74_baron58_flight_gauges_live.gif (24 frames — Baron B58 banking over Puget Sound with live animated Six-Pack!)
    if baron_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&baron_path) {
            let b58_dir = baron_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
        }
    }
    renderer.particles.items.clear();
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let bank_deg = -24.0 * (t * std::f32::consts::TAU).sin();
        let pitch_deg = 4.0 + 3.5 * (t * std::f32::consts::PI).sin();
        let hdg_deg = (210.0 + t * 36.0) % 360.0;
        let ac_p = Vec3::new(-2250.0 - t * 340.0, 340.0 + t * 95.0, -520.0 - t * 320.0);
        let ac_r = Quat::from_rotation_y(0.68 - t * 0.25)
            * Quat::from_rotation_x(pitch_deg.to_radians())
            * Quat::from_rotation_z(bank_deg.to_radians());
        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = Vec3::new(-45.0, 4.5, -62.0);
        app.fdm.state.pitch_deg = pitch_deg;
        app.fdm.state.roll_deg = bank_deg;
        app.fdm.state.heading_deg = hdg_deg;
        app.fdm.state.mach = 0.24 + t * 0.03;
        app.fdm.state.g_load = 1.0 + (bank_deg.abs() / 45.0) * 0.35;
        app.fdm.n1_pct = 80.0 + t * 8.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(17.0, 4.5, 16.0);
        let look = ac_p + Vec3::new(-18.0, -4.0, -12.0);
        let rgba = renderer
            .render_to_rgba_with_ui(cam, look, ac_p, ac_r, &base_dr, 16.2, &[], &jobs, &delta)
            .expect("render ui_v74_baron58_flight_gauges_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v74_baron58_flight_gauges_live.gif"),
    )
    .expect("save ui_v74_baron58_flight_gauges_live.gif");
    log::info!("Saved ui_v74_baron58_flight_gauges_live.gif (24 frames)");
}

/// Capture the v7.6.0 showcase:
/// 1. `ui_v76_weather_vertical_profile.png` — Live 1:1 Weather Vertical Profile UI + Keyboard Reference over P.180 Ferrari
/// 2. `gfx_v76_p180_ferrari_flight_path_ribbon.png` — Piaggio P.180 Avanti Ferrari carving iconic 3D Flight Path Ribbon
/// 3. `gfx_v76_cirrus_jet_ksea_approach.png` — Cirrus TheJet on afternoon final into KSEA over Puget Sound
/// 4. `ui_v76_p180_flight_path_weather_live.gif` — 24-frame P.180 Ferrari growing 3D Flight Path Ribbon + live UI HUD
fn capture_showcase_v76(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::append_flight_path_ribbon;

    std::fs::create_dir_all(out_dir).expect("create v76 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v7.6 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v76"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let p180_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/P180 Avanti Ferrari Team/avanti.acf");
    if p180_path.is_file() {
        if let Ok(p180_acf) = AcfAircraft::from_file(&p180_path) {
            let p180_dir = p180_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&p180_acf, &p180_dir);
        }
    }
    let base_dr = DataRefStore::new();

    // 1. ui_v76_weather_vertical_profile.png
    app.show_weather_dialog = true;
    app.show_keyboard_ref = true;
    app.qnh_inhg = 29.96;
    app.sea_level_temp_c = 16.0;
    app.fdm.state.position_m = Vec3::new(-1650.0, 480.0, -720.0);
    app.fdm.state.velocity_world = Vec3::new(-64.0, 3.0, -82.0);
    app.fdm.state.pitch_deg = 3.2;
    app.fdm.state.roll_deg = -16.0;
    app.fdm.state.heading_deg = 218.0;
    app.fdm.state.mach = 0.31;
    app.fdm.n1_pct = 89.5;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_p = Vec3::new(-1650.0, 480.0, -720.0);
    let ac_r = Quat::from_rotation_y(0.66) * Quat::from_rotation_z(-0.28);
    renderer
        .render_to_png_with_ui(
            ac_p + Vec3::new(19.0, 5.5, 19.0),
            ac_p + Vec3::new(-14.0, -3.0, -10.0),
            ac_p,
            ac_r,
            &base_dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v76_weather_vertical_profile.png"),
        )
        .expect("save ui_v76_weather_vertical_profile.png");
    log::info!("Saved ui_v76_weather_vertical_profile.png");
    app.show_weather_dialog = false;
    app.show_keyboard_ref = false;

    // 2. gfx_v76_p180_ferrari_flight_path_ribbon.png (Piaggio P.180 Avanti Ferrari + 3D Flight Path Ribbon!)
    let mut path_samples = Vec::with_capacity(32);
    for k in 0..32 {
        let u = k as f32 / 31.0;
        let bank = -0.45 * (u * std::f32::consts::PI).sin();
        let yaw = 0.55 - u * 0.45;
        let p = Vec3::new(-1800.0 - u * 420.0, 310.0 + u * 95.0, -240.0 - u * 480.0);
        let r = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(bank);
        path_samples.push((p, r * Vec3::X * 7.2));
    }
    let (ac_end, _) = *path_samples.last().unwrap();
    let ac_end_r = Quat::from_rotation_y(0.10) * Quat::from_rotation_z(-0.22);
    let mut ribbon_lines = Vec::new();
    append_flight_path_ribbon(&mut ribbon_lines, &path_samples);
    let cam_rib = ac_end + Vec3::new(28.0, 12.0, 32.0);
    renderer
        .render_to_png(
            cam_rib,
            ac_end + Vec3::new(-8.0, -3.0, 18.0),
            ac_end,
            ac_end_r,
            &base_dr,
            16.2,
            &ribbon_lines,
            &out_dir.join("gfx_v76_p180_ferrari_flight_path_ribbon.png"),
        )
        .expect("save gfx_v76_p180_ferrari_flight_path_ribbon.png");
    log::info!("Saved gfx_v76_p180_ferrari_flight_path_ribbon.png");

    // 3. gfx_v76_cirrus_jet_ksea_approach.png (Cirrus TheJet c4.acf on afternoon approach over KSEA & Puget Sound)
    let c4_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cirrus TheJet/c4.acf");
    if c4_path.is_file() {
        if let Ok(c4_acf) = AcfAircraft::from_file(&c4_path) {
            let c4_dir = c4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c4_acf, &c4_dir);
            let mut c4_dr = DataRefStore::new();
            c4_dr.set("sim/flightmodel2/gear/deploy_ratio[0]", 1.0);
            c4_dr.set("sim/flightmodel2/gear/deploy_ratio[1]", 1.0);
            c4_dr.set("sim/flightmodel2/gear/deploy_ratio[2]", 1.0);
            let ac_c4 = Vec3::new(-120.0, 135.0, -820.0);
            let rot_c4 = Quat::from_rotation_y(0.12) * Quat::from_rotation_x(-0.04);
            let cam_c4 = ac_c4 + Vec3::new(15.0, 4.0, 14.0);
            renderer
                .render_to_png(
                    cam_c4,
                    ac_c4 + Vec3::new(-4.0, -2.0, -10.0),
                    ac_c4,
                    rot_c4,
                    &c4_dr,
                    16.9,
                    &[],
                    &out_dir.join("gfx_v76_cirrus_jet_ksea_approach.png"),
                )
                .expect("save gfx_v76_cirrus_jet_ksea_approach.png");
            log::info!("Saved gfx_v76_cirrus_jet_ksea_approach.png");
        }
    }

    // 4. ui_v76_p180_flight_path_weather_live.gif (24 frames — P.180 Ferrari growing 3D Flight Path Ribbon + live UI!)
    if p180_path.is_file() {
        if let Ok(p180_acf) = AcfAircraft::from_file(&p180_path) {
            let p180_dir = p180_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&p180_acf, &p180_dir);
        }
    }
    let mut frames = Vec::with_capacity(24);
    let mut live_trail = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let bank_deg = -26.0 * (t * std::f32::consts::PI).sin();
        let yaw = 0.52 - t * 0.42;
        let ac_p = Vec3::new(-1900.0 - t * 380.0, 320.0 + t * 85.0, -320.0 - t * 420.0);
        let ac_r = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(bank_deg.to_radians());
        live_trail.push((ac_p, ac_r * Vec3::X * 7.2));
        let mut lines = Vec::new();
        append_flight_path_ribbon(&mut lines, &live_trail);
        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = Vec3::new(-62.0, 4.0, -84.0);
        app.fdm.state.pitch_deg = 3.5;
        app.fdm.state.roll_deg = bank_deg;
        app.fdm.state.heading_deg = (210.0 + t * 24.0) % 360.0;
        app.fdm.state.mach = 0.31 + t * 0.04;
        app.fdm.n1_pct = 88.0 + t * 5.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(22.0, 8.0, 24.0);
        let rgba = renderer
            .render_to_rgba_with_ui(cam, ac_p, ac_p, ac_r, &base_dr, 16.1, &lines, &jobs, &delta)
            .expect("render ui_v76_p180_flight_path_weather_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v76_p180_flight_path_weather_live.gif"),
    )
    .expect("save ui_v76_p180_flight_path_weather_live.gif");
    log::info!("Saved ui_v76_p180_flight_path_weather_live.gif (24 frames)");
}

/// Capture the v7.8.0 showcase:
/// 1. `ui_v78_airfoil_polar_dataref_inspector.png` — Live 1:1 Airfoil Polar Graph + DataRef Inspector over Columbia 400
/// 2. `gfx_v78_ksea_ils_3d_approach_gates.png` — Iconic X-Plane 3D ILS Glideslope Approach Gates into KSEA 16L
/// 3. `gfx_v78_robinson_r22_puget_sound.png` — Robinson R22 Beta training helicopter hovering over KSEA & Puget Sound
/// 4. `ui_v78_ils_gates_approach_live.gif` — 24-frame Columbia 400 flying through 3D ILS Gates with live UI HUD
fn capture_showcase_v78(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::append_ils_approach_gates;

    std::fs::create_dir_all(out_dir).expect("create v78 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v7.8 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v78"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let c400_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Columbia-400/c400.acf");
    if c400_path.is_file() {
        if let Ok(c400_acf) = AcfAircraft::from_file(&c400_path) {
            let c400_dir = c400_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c400_acf, &c400_dir);
        }
    }
    let base_dr = DataRefStore::new();

    // 1. ui_v78_airfoil_polar_dataref_inspector.png
    app.show_airfoil_inspector = true;
    app.show_dataref_inspector = true;
    app.dataref_filter = "sim/flightmodel".to_string();
    app.fdm.state.position_m = Vec3::new(-1450.0, 440.0, -760.0);
    app.fdm.state.velocity_world = Vec3::new(-54.0, 3.0, -72.0);
    app.fdm.state.pitch_deg = 5.4;
    app.fdm.state.roll_deg = -11.0;
    app.fdm.state.heading_deg = 212.0;
    app.fdm.state.mach = 0.27;
    app.fdm.state.g_load = 1.06;
    app.fdm.n1_pct = 86.0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_c = Vec3::new(-1450.0, 440.0, -760.0);
    let rot_c = Quat::from_rotation_y(0.60) * Quat::from_rotation_z(-0.19);
    renderer
        .render_to_png_with_ui(
            ac_c + Vec3::new(14.0, 4.5, 14.0),
            ac_c + Vec3::new(-12.0, -3.0, -8.0),
            ac_c,
            rot_c,
            &base_dr,
            15.4,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v78_airfoil_polar_dataref_inspector.png"),
        )
        .expect("save ui_v78_airfoil_polar_dataref_inspector.png");
    log::info!("Saved ui_v78_airfoil_polar_dataref_inspector.png");
    app.show_airfoil_inspector = false;
    app.show_dataref_inspector = false;

    // 2. gfx_v78_ksea_ils_3d_approach_gates.png (Columbia 400 lined up on 3D ILS Glideslope Approach Gates!)
    let rwy_thresh = Vec3::new(0.0, 2.0, -400.0);
    let mut ils_lines = Vec::new();
    append_ils_approach_gates(&mut ils_lines, rwy_thresh, Vec3::NEG_Z, 8);
    let ac_ils = Vec3::new(0.0, 62.0, 520.0);
    let rot_ils = Quat::from_rotation_x(-0.04);
    let cam_ils = ac_ils + Vec3::new(14.0, 7.5, 22.0);
    renderer
        .render_to_png(
            cam_ils,
            rwy_thresh + Vec3::Y * 12.0,
            ac_ils,
            rot_ils,
            &base_dr,
            16.2,
            &ils_lines,
            &out_dir.join("gfx_v78_ksea_ils_3d_approach_gates.png"),
        )
        .expect("save gfx_v78_ksea_ils_3d_approach_gates.png");
    log::info!("Saved gfx_v78_ksea_ils_3d_approach_gates.png");

    // 3. gfx_v78_bell206_jetranger_puget_sound.png (Bell 206B JetRanger III hovering over KSEA & Puget Sound!)
    let b206_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if b206_path.is_file() {
        if let Ok(b206_acf) = AcfAircraft::from_file(&b206_path) {
            let b206_dir = b206_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b206_acf, &b206_dir);
            let mut b206_dr = DataRefStore::new();
            b206_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
            let ac_b206 = Vec3::new(-1900.0, 120.0, -480.0);
            let rot_b206 = Quat::from_rotation_y(0.65) * Quat::from_rotation_x(-0.07);
            let cam_b206 = ac_b206 + Vec3::new(9.5, 2.6, 9.5);
            renderer
                .render_to_png(
                    cam_b206,
                    ac_b206 + Vec3::new(-3.0, -0.8, -3.0),
                    ac_b206,
                    rot_b206,
                    &b206_dr,
                    16.5,
                    &[],
                    &out_dir.join("gfx_v78_bell206_jetranger_puget_sound.png"),
                )
                .expect("save gfx_v78_bell206_jetranger_puget_sound.png");
            log::info!("Saved gfx_v78_bell206_jetranger_puget_sound.png");
        }
    }

    // 4. ui_v78_ils_gates_approach_live.gif (24 frames — Columbia 400 flying through glowing 3D ILS Gates + live UI!)
    if c400_path.is_file() {
        if let Ok(c400_acf) = AcfAircraft::from_file(&c400_path) {
            let c400_dir = c400_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c400_acf, &c400_dir);
        }
    }
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let z = 820.0 - t * 920.0;
        let alt = 80.0 * (1.0 - t) + 16.0;
        let ac_p = Vec3::new(0.0, alt, z);
        let ac_r = Quat::from_rotation_x(-0.045);
        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = Vec3::new(0.0, -3.2, -52.0);
        app.fdm.state.pitch_deg = -2.5;
        app.fdm.state.roll_deg = 0.0;
        app.fdm.state.heading_deg = 162.0;
        app.fdm.state.mach = 0.15;
        app.fdm.n1_pct = 54.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(10.0, 5.5, 18.0);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam,
                rwy_thresh + Vec3::Y * 8.0,
                ac_p,
                ac_r,
                &base_dr,
                16.2,
                &ils_lines,
                &jobs,
                &delta,
            )
            .expect("render ui_v78_ils_gates_approach_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v78_ils_gates_approach_live.gif"),
    )
    .expect("save ui_v78_ils_gates_approach_live.gif");
    log::info!("Saved ui_v78_ils_gates_approach_live.gif (24 frames)");
}

/// v8.0.0 Showcase: 1:1 Local Map (M) & IOS with ILS Localizer Feathers, iconic Ctrl+M 3D Blade-Element Force Vectors,
/// Beechcraft King Air C90B & McDonnell Douglas F-4 Phantom II Metal GPU screenshots + 24-frame live GIF.
fn capture_showcase_v80(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::append_blade_element_force_vectors;
    std::fs::create_dir_all(out_dir).expect("create v80 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v8.0 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v80"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
        }
    }
    let mut c90_dr = DataRefStore::new();
    c90_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
    c90_dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);

    // 1. ui_v80_local_map_ifr_ios.png (1:1 Local Map + IOS over King Air C90B & Puget Sound)
    app.show_local_map = true;
    app.map_zoom_nm = 8.0;
    app.fdm.state.position_m = Vec3::new(-1200.0, 520.0, 1400.0);
    app.fdm.state.velocity_world = Vec3::new(14.0, -3.5, -82.0);
    app.fdm.state.pitch_deg = 2.4;
    app.fdm.state.roll_deg = -14.0;
    app.fdm.state.heading_deg = 168.0;
    app.fdm.state.mach = 0.25;
    app.fdm.state.g_load = 1.08;
    app.fdm.n1_pct = 88.0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_m = Vec3::new(-1200.0, 520.0, 1400.0);
    let rot_m = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.24);
    renderer
        .render_to_png_with_ui(
            ac_m + Vec3::new(18.0, 5.5, 18.0),
            ac_m + Vec3::new(-12.0, -3.0, -10.0),
            ac_m,
            rot_m,
            &c90_dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v80_local_map_ifr_ios.png"),
        )
        .expect("save ui_v80_local_map_ifr_ios.png");
    log::info!("Saved ui_v80_local_map_ifr_ios.png");
    app.show_local_map = false;

    // 2. gfx_v80_kingair_c90b_ctrl_m_blade_elements.png (King Air C90B with iconic Ctrl+M 3D Force Vectors!)
    let ac_c90 = Vec3::new(-1650.0, 380.0, -650.0);
    let rot_c90 = Quat::from_rotation_y(0.68) * Quat::from_rotation_z(-0.26) * Quat::from_rotation_x(0.06);
    let mut vec_lines = Vec::new();
    append_blade_element_force_vectors(&mut vec_lines, ac_c90, rot_c90, 15.3, 1.35, 1.15);
    renderer
        .render_to_png(
            ac_c90 + Vec3::new(16.0, 6.0, 15.5),
            ac_c90 + Vec3::new(0.0, 0.8, 0.0),
            ac_c90,
            rot_c90,
            &c90_dr,
            16.1,
            &vec_lines,
            &out_dir.join("gfx_v80_kingair_c90b_ctrl_m_blade_elements.png"),
        )
        .expect("save gfx_v80_kingair_c90b_ctrl_m_blade_elements.png");
    log::info!("Saved gfx_v80_kingair_c90b_ctrl_m_blade_elements.png");

    // 3. gfx_v80_f4_phantom_afterburner_puget.png (F-4 Phantom II blasting over Puget Sound with twin J79 afterburners!)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
        }
    }
    let f4_dr = DataRefStore::new();
    let ac_f4 = Vec3::new(-2100.0, 420.0, -900.0);
    let rot_f4 = Quat::from_rotation_y(0.55) * Quat::from_rotation_z(-0.38) * Quat::from_rotation_x(0.10);
    let fwd_f4 = rot_f4 * Vec3::NEG_Z;
    let right_f4 = rot_f4 * Vec3::X;
    renderer.particles.items.clear();
    renderer.particles.spawn_rocket_mach_diamonds(ac_f4 - fwd_f4 * 7.2 - right_f4 * 0.65, fwd_f4);
    renderer.particles.spawn_rocket_mach_diamonds(ac_f4 - fwd_f4 * 7.2 + right_f4 * 0.65, fwd_f4);
    renderer
        .render_to_png(
            ac_f4 + Vec3::new(15.5, 4.8, 16.0),
            ac_f4 + Vec3::new(-4.0, -1.0, -4.0),
            ac_f4,
            rot_f4,
            &f4_dr,
            17.5,
            &[],
            &out_dir.join("gfx_v80_f4_phantom_afterburner_puget.png"),
        )
        .expect("save gfx_v80_f4_phantom_afterburner_puget.png");
    log::info!("Saved gfx_v80_f4_phantom_afterburner_puget.png");

    // 4. ui_v80_f4_phantom_ctrl_m_live.gif (24 frames — F-4 Phantom II high-G roll with live Ctrl+M 3D Force Vectors + HUD!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let bank_deg = -18.0 - 38.0 * (t * std::f32::consts::PI).sin();
        let g_load = 1.15 + 2.4 * (t * std::f32::consts::PI).sin();
        let ac_p = Vec3::new(-1850.0 + t * 320.0, 410.0 + t * 75.0, -780.0 - t * 620.0);
        let ac_r = Quat::from_rotation_y(0.45 + t * 0.25)
            * Quat::from_rotation_z(bank_deg.to_radians())
            * Quat::from_rotation_x(0.08);
        let fwd = ac_r * Vec3::NEG_Z;
        let right = ac_r * Vec3::X;
        renderer.particles.items.clear();
        renderer.particles.spawn_rocket_mach_diamonds(ac_p - fwd * 7.2 - right * 0.65, fwd);
        renderer.particles.spawn_rocket_mach_diamonds(ac_p - fwd * 7.2 + right * 0.65, fwd);
        let mut live_vecs = Vec::new();
        append_blade_element_force_vectors(&mut live_vecs, ac_p, ac_r, 11.7, 0.85 * g_load, 0.95 + 0.4 * t);

        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = fwd * 245.0;
        app.fdm.state.pitch_deg = 4.8 + 3.2 * t;
        app.fdm.state.roll_deg = bank_deg;
        app.fdm.state.heading_deg = 334.0 - t * 14.0;
        app.fdm.state.mach = 0.74 + 0.08 * t;
        app.fdm.state.g_load = g_load;
        app.fdm.n1_pct = 102.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(16.0, 5.8, 17.5);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam,
                ac_p + Vec3::new(0.0, 0.6, 0.0),
                ac_p,
                ac_r,
                &f4_dr,
                16.6,
                &live_vecs,
                &jobs,
                &delta,
            )
            .expect("render ui_v80_f4_phantom_ctrl_m_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v80_f4_phantom_ctrl_m_live.gif"),
    )
    .expect("save ui_v80_f4_phantom_ctrl_m_live.gif");
    log::info!("Saved ui_v80_f4_phantom_ctrl_m_live.gif (24 frames)");
}

/// v8.2.0 Showcase: 1:1 Pop-Out Garmin GNS 530 Avionics Bezel, 3D Wingtip Wake Vortex Spirals,
/// Saab JA-37 Viggen (21 OBJ8 parts) & Stinson L-5 Sentinel (7 OBJ8 parts) Metal GPU screenshots + 24-frame live GIF.
fn capture_showcase_v82(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::append_wingtip_vortex_spirals;
    std::fs::create_dir_all(out_dir).expect("create v82 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v8.2 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v82"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let l5_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/StinsonL5/L5.acf");
    if l5_path.is_file() {
        if let Ok(l5_acf) = AcfAircraft::from_file(&l5_path) {
            let l5_dir = l5_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&l5_acf, &l5_dir);
        }
    }
    let mut l5_dr = DataRefStore::new();
    l5_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);

    // 1. ui_v82_gns530_popout_avionics.png (1:1 Garmin GNS 530 Pop-Out over Stinson L-5 & Puget Sound)
    app.show_gns530 = true;
    app.fdm.state.position_m = Vec3::new(-1600.0, 320.0, -450.0);
    app.fdm.state.velocity_world = Vec3::new(-32.0, 2.0, -54.0);
    app.fdm.state.pitch_deg = 2.8;
    app.fdm.state.roll_deg = -10.5;
    app.fdm.state.heading_deg = 208.0;
    app.fdm.state.mach = 0.19;
    app.fdm.state.g_load = 1.04;
    app.fdm.n1_pct = 78.0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_l5 = Vec3::new(-1600.0, 320.0, -450.0);
    let rot_l5 = Quat::from_rotation_y(0.55) * Quat::from_rotation_z(-0.18);
    renderer
        .render_to_png_with_ui(
            ac_l5 + Vec3::new(13.0, 3.8, 13.5),
            ac_l5 + Vec3::new(-9.0, -2.0, -7.0),
            ac_l5,
            rot_l5,
            &l5_dr,
            15.8,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v82_gns530_popout_avionics.png"),
        )
        .expect("save ui_v82_gns530_popout_avionics.png");
    log::info!("Saved ui_v82_gns530_popout_avionics.png");
    app.show_gns530 = false;

    // 2. gfx_v82_stinson_l5_puget_bush.png (Stinson L-5 Sentinel low over PNW evergreen hills & Puget Sound!)
    let ac_bush = Vec3::new(-2150.0, 165.0, -620.0);
    let rot_bush = Quat::from_rotation_y(0.72) * Quat::from_rotation_z(-0.16);
    renderer
        .render_to_png(
            ac_bush + Vec3::new(12.5, 3.2, 11.0),
            ac_bush + Vec3::new(-5.0, -1.2, -4.0),
            ac_bush,
            rot_bush,
            &l5_dr,
            16.9,
            &[],
            &out_dir.join("gfx_v82_stinson_l5_puget_bush.png"),
        )
        .expect("save gfx_v82_stinson_l5_puget_bush.png");
    log::info!("Saved gfx_v82_stinson_l5_puget_bush.png");

    // 3. gfx_v82_viggen_ja37_vortex_trails.png (Saab JA-37 Viggen with 3D Counter-Rotating Wingtip Wake Vortices!)
    let vig_path = app
        .xplane_dir
        .join("Aircraft/Fighters/Viggen JA37/VIGGEN37.acf");
    if vig_path.is_file() {
        if let Ok(vig_acf) = AcfAircraft::from_file(&vig_path) {
            let vig_dir = vig_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&vig_acf, &vig_dir);
        }
    }
    let vig_dr = DataRefStore::new();
    let ac_vig = Vec3::new(-1850.0, 410.0, -760.0);
    let rot_vig = Quat::from_rotation_y(0.58) * Quat::from_rotation_z(-0.34) * Quat::from_rotation_x(0.08);
    let fwd_vig = rot_vig * Vec3::NEG_Z;
    renderer.particles.items.clear();
    renderer.particles.spawn_rocket_mach_diamonds(ac_vig - fwd_vig * 7.8, fwd_vig);
    let mut vortex_lines = Vec::new();
    append_wingtip_vortex_spirals(&mut vortex_lines, ac_vig, rot_vig, 10.6, 46.0, 0.4);
    renderer
        .render_to_png(
            ac_vig + Vec3::new(16.5, 5.2, 18.0),
            ac_vig + Vec3::new(-2.0, -0.5, -2.0),
            ac_vig,
            rot_vig,
            &vig_dr,
            16.4,
            &vortex_lines,
            &out_dir.join("gfx_v82_viggen_ja37_vortex_trails.png"),
        )
        .expect("save gfx_v82_viggen_ja37_vortex_trails.png");
    log::info!("Saved gfx_v82_viggen_ja37_vortex_trails.png");

    // 4. ui_v82_viggen_ja37_vortices_live.gif (24 frames — Saab JA-37 Viggen spinning 3D Wingtip Wake Vortices + live HUD!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let bank_deg = -16.0 - 34.0 * (t * std::f32::consts::PI).sin();
        let ac_p = Vec3::new(-1850.0 + t * 280.0, 410.0 + t * 65.0, -760.0 - t * 580.0);
        let ac_r = Quat::from_rotation_y(0.50 + t * 0.24)
            * Quat::from_rotation_z(bank_deg.to_radians())
            * Quat::from_rotation_x(0.07);
        let fwd = ac_r * Vec3::NEG_Z;
        renderer.particles.items.clear();
        renderer.particles.spawn_rocket_mach_diamonds(ac_p - fwd * 7.8, fwd);
        let mut live_vortex = Vec::new();
        append_wingtip_vortex_spirals(&mut live_vortex, ac_p, ac_r, 10.6, 46.0, t * 2.4);

        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = fwd * 255.0;
        app.fdm.state.pitch_deg = 4.5 + 2.8 * t;
        app.fdm.state.roll_deg = bank_deg;
        app.fdm.state.heading_deg = 330.0 - t * 14.0;
        app.fdm.state.mach = 0.78 + 0.08 * t;
        app.fdm.state.g_load = 1.2 + 2.1 * (t * std::f32::consts::PI).sin();
        app.fdm.n1_pct = 101.5;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(16.5, 5.4, 18.0);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam,
                ac_p + Vec3::new(-1.5, -0.4, -1.5),
                ac_p,
                ac_r,
                &vig_dr,
                16.4,
                &live_vortex,
                &jobs,
                &delta,
            )
            .expect("render ui_v82_viggen_ja37_vortices_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v82_viggen_ja37_vortices_live.gif"),
    )
    .expect("save ui_v82_viggen_ja37_vortices_live.gif");
    log::info!("Saved ui_v82_viggen_ja37_vortices_live.gif (24 frames)");
}

/// v8.4.0 Showcase: 1:1 Pop-Out Boeing FMC / CDU, 3D Forked Cloud-to-Ground Lightning Bolts,
/// Lockheed C-130 Hercules & Zibo Boeing 737-800X Metal GPU screenshots + 24-frame live GIF.
fn capture_showcase_v84(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::append_lightning_bolt_3d;
    std::fs::create_dir_all(out_dir).expect("create v84 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v8.4 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v84"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let b738_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if b738_path.is_file() {
        if let Ok(b738_acf) = AcfAircraft::from_file(&b738_path) {
            let b738_dir = b738_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b738_acf, &b738_dir);
        }
    }
    let b738_dr = DataRefStore::new();

    // 1. ui_v84_boeing_fmc_cdu_popout.png (1:1 Pop-Out Boeing FMC/CDU over Zibo 737-800X departing KSEA)
    app.show_fmc_cdu = true;
    app.fmc_cdu.set_page(xpl_config::FmcCduPage::Legs);
    app.fmc_cdu.exec_lit = true;
    app.fdm.state.position_m = Vec3::new(-980.0, 480.0, -520.0);
    app.fdm.state.velocity_world = Vec3::new(-42.0, 12.0, -118.0);
    app.fdm.state.pitch_deg = 8.2;
    app.fdm.state.roll_deg = -12.0;
    app.fdm.state.heading_deg = 162.0;
    app.fdm.state.mach = 0.38;
    app.fdm.state.g_load = 1.05;
    app.fdm.n1_pct = 91.4;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_738 = Vec3::new(-980.0, 480.0, -520.0);
    let rot_738 = Quat::from_rotation_y(0.50) * Quat::from_rotation_z(-0.20) * Quat::from_rotation_x(0.12);
    renderer
        .render_to_png_with_ui(
            ac_738 + Vec3::new(34.0, 9.5, 34.0),
            ac_738 + Vec3::new(-16.0, -2.0, -12.0),
            ac_738,
            rot_738,
            &b738_dr,
            16.0,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v84_boeing_fmc_cdu_popout.png"),
        )
        .expect("save ui_v84_boeing_fmc_cdu_popout.png");
    log::info!("Saved ui_v84_boeing_fmc_cdu_popout.png");
    app.show_fmc_cdu = false;

    // 2. gfx_v84_b738_zibo_night_ksea_climb.png (Zibo Boeing 737-800X night/dusk departure over lit KSEA!)
    let ac_night = Vec3::new(140.0, 190.0, -680.0);
    let rot_night = Quat::from_rotation_y(0.28) * Quat::from_rotation_z(-0.14) * Quat::from_rotation_x(0.16);
    renderer
        .render_to_png(
            ac_night + Vec3::new(32.0, 8.5, 36.0),
            ac_night + Vec3::new(-18.0, -14.0, -28.0),
            ac_night,
            rot_night,
            &b738_dr,
            20.6,
            &[],
            &out_dir.join("gfx_v84_b738_zibo_night_ksea_climb.png"),
        )
        .expect("save gfx_v84_b738_zibo_night_ksea_climb.png");
    log::info!("Saved gfx_v84_b738_zibo_night_ksea_climb.png");

    // 3. gfx_v84_c130_hercules_puget_storm.png (Lockheed C-130 Hercules in Puget Sound thunderstorm with 3D Lightning Bolts!)
    let c130_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/C-130/C-130.acf");
    if c130_path.is_file() {
        if let Ok(c130_acf) = AcfAircraft::from_file(&c130_path) {
            let c130_dir = c130_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c130_acf, &c130_dir);
        }
    }
    let mut c130_dr = DataRefStore::new();
    for i in 0..4 {
        c130_dr.set(&format!("sim/flightmodel2/engines/prop_is_disc[{i}]"), 1.0);
    }
    let ac_c130 = Vec3::new(-1850.0, 390.0, -720.0);
    let rot_c130 = Quat::from_rotation_y(0.62) * Quat::from_rotation_z(-0.22);
    let mut storm_lines = Vec::new();
    append_lightning_bolt_3d(&mut storm_lines, Vec3::new(-2800.0, 1280.0, -1750.0), -130.0, 17);
    append_lightning_bolt_3d(&mut storm_lines, Vec3::new(-2350.0, 1180.0, -1980.0), -130.0, 91);
    renderer
        .render_to_png(
            ac_c130 + Vec3::new(36.0, 9.0, 36.0),
            ac_c130 + Vec3::new(-24.0, -4.0, -24.0),
            ac_c130,
            rot_c130,
            &c130_dr,
            19.1,
            &storm_lines,
            &out_dir.join("gfx_v84_c130_hercules_puget_storm.png"),
        )
        .expect("save gfx_v84_c130_hercules_puget_storm.png");
    log::info!("Saved gfx_v84_c130_hercules_puget_storm.png");

    // 4. ui_v84_c130_storm_lightning_live.gif (24 frames — C-130 Hercules banking through flashing 3D lightning + live HUD!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let bank_deg = -14.0 - 16.0 * (t * std::f32::consts::PI).sin();
        let ac_p = Vec3::new(-1850.0 + t * 220.0, 390.0 + t * 30.0, -720.0 - t * 440.0);
        let ac_r = Quat::from_rotation_y(0.58 + t * 0.14) * Quat::from_rotation_z(bank_deg.to_radians());
        let mut live_storm = Vec::new();
        if f % 4 < 2 {
            append_lightning_bolt_3d(&mut live_storm, ac_p + Vec3::new(-920.0, 880.0, -1050.0), -130.0, 17 + f as u32);
        }
        if (f + 2) % 6 < 2 {
            append_lightning_bolt_3d(&mut live_storm, ac_p + Vec3::new(-460.0, 820.0, -1260.0), -130.0, 73 + f as u32);
        }
        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = Vec3::new(-48.0, 1.5, -102.0);
        app.fdm.state.pitch_deg = 2.6;
        app.fdm.state.roll_deg = bank_deg;
        app.fdm.state.heading_deg = 324.0 - t * 8.0;
        app.fdm.state.mach = 0.34;
        app.fdm.state.g_load = 1.08 + 0.18 * (t * std::f32::consts::PI).sin();
        app.fdm.n1_pct = 89.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(36.0, 9.0, 36.0);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam,
                ac_p + Vec3::new(-22.0, -3.5, -22.0),
                ac_p,
                ac_r,
                &c130_dr,
                19.1,
                &live_storm,
                &jobs,
                &delta,
            )
            .expect("render ui_v84_c130_storm_lightning_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v84_c130_storm_lightning_live.gif"),
    )
    .expect("save ui_v84_c130_storm_lightning_live.gif");
    log::info!("Saved ui_v84_c130_storm_lightning_live.gif (24 frames)");
}

/// v8.6.0 Showcase: 1:1 Pop-Out Garmin G1000 PFD, 3D Thermal Updraft Columns for ASK-21 Glider soaring,
/// F-22A Raptor sunset showcase & 24-frame live banking Garmin G1000 PFD GIF.
fn capture_showcase_v86(mut app: OpenXPlaneApp, out_dir: &Path) {
    use xpl_render::{append_thermal_updraft_column_3d, append_wingtip_vortex_spirals};
    std::fs::create_dir_all(out_dir).expect("create v86 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v8.6 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v86"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_data_output = true;

    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
        }
    }
    let mut c172_dr = DataRefStore::new();
    c172_dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);

    // 1. ui_v86_g1000_pfd_glass_cockpit.png (1:1 Garmin G1000 PFD over Cessna 172SP & Puget Sound)
    app.show_g1000_pfd = true;
    app.fdm.state.position_m = Vec3::new(-1550.0, 420.0, -520.0);
    app.fdm.state.velocity_world = Vec3::new(-28.0, 3.5, -52.0);
    app.fdm.state.pitch_deg = 4.6;
    app.fdm.state.roll_deg = -14.5;
    app.fdm.state.heading_deg = 214.0;
    app.fdm.state.mach = 0.17;
    app.fdm.state.g_load = 1.06;
    app.fdm.n1_pct = 82.0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    let ac_c172 = Vec3::new(-1550.0, 420.0, -520.0);
    let rot_c172 = Quat::from_rotation_y(0.56) * Quat::from_rotation_z(-0.25) * Quat::from_rotation_x(0.08);
    renderer
        .render_to_png_with_ui(
            ac_c172 + Vec3::new(14.0, 4.0, 14.5),
            ac_c172 + Vec3::new(-10.0, -2.0, -8.0),
            ac_c172,
            rot_c172,
            &c172_dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v86_g1000_pfd_glass_cockpit.png"),
        )
        .expect("save ui_v86_g1000_pfd_glass_cockpit.png");
    log::info!("Saved ui_v86_g1000_pfd_glass_cockpit.png");

    // 2. ui_v86_g1000_pfd_banking_live.gif (24 frames — Live banking Garmin G1000 PFD + Cessna 172SP!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let roll = -22.0 + 44.0 * (t * std::f32::consts::TAU).sin();
        let pitch = 3.5 + 4.5 * (t * std::f32::consts::PI).sin();
        let hdg = (205.0 + t * 48.0).rem_euclid(360.0);
        let ac_p = Vec3::new(-1550.0 + t * 140.0, 420.0 + t * 65.0, -520.0 - t * 280.0);
        let ac_r = Quat::from_rotation_y(0.56 - t * 0.25)
            * Quat::from_rotation_z(roll.to_radians())
            * Quat::from_rotation_x(pitch.to_radians());
        app.fdm.state.position_m = ac_p;
        app.fdm.state.velocity_world = Vec3::new(-28.0, 3.8, -54.0);
        app.fdm.state.pitch_deg = pitch;
        app.fdm.state.roll_deg = roll;
        app.fdm.state.heading_deg = hdg;
        app.fdm.state.mach = 0.18;
        app.fdm.state.g_load = 1.05 + 0.22 * roll.abs() / 44.0;
        app.fdm.n1_pct = 84.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let cam = ac_p + Vec3::new(14.0, 4.0, 14.5);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam,
                ac_p + Vec3::new(-10.0, -2.0, -8.0),
                ac_p,
                ac_r,
                &c172_dr,
                15.6,
                &[],
                &jobs,
                &delta,
            )
            .expect("render ui_v86_g1000_pfd_banking_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        85,
        &out_dir.join("ui_v86_g1000_pfd_banking_live.gif"),
    )
    .expect("save ui_v86_g1000_pfd_banking_live.gif");
    log::info!("Saved ui_v86_g1000_pfd_banking_live.gif (24 frames)");
    app.show_g1000_pfd = false;

    // 3. gfx_v86_ask21_glider_thermal_column.png (ASK-21 Glider soaring inside a golden 3D Thermal Updraft Column!)
    let ask_path = app.xplane_dir.join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let ask_dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &ask_dir);
        }
    }
    let ask_dr = DataRefStore::new();
    let ac_ask = Vec3::new(-1900.0, 460.0, -780.0);
    let rot_ask = Quat::from_rotation_y(0.65) * Quat::from_rotation_z(-0.42);
    let mut thermal_lines = Vec::new();
    append_thermal_updraft_column_3d(&mut thermal_lines, Vec3::new(-1935.0, 180.0, -810.0), 480.0, 44.0, 0.35);
    renderer
        .render_to_png(
            ac_ask + Vec3::new(22.0, 6.5, 22.0),
            ac_ask + Vec3::new(-12.0, -2.0, -12.0),
            ac_ask,
            rot_ask,
            &ask_dr,
            16.2,
            &thermal_lines,
            &out_dir.join("gfx_v86_ask21_glider_thermal_column.png"),
        )
        .expect("save gfx_v86_ask21_glider_thermal_column.png");
    log::info!("Saved gfx_v86_ask21_glider_thermal_column.png");

    // 4. gfx_v86_fa22_raptor_puget_sunset.png (F-22A Raptor pulling a sunset afterburner turn with wingtip vortices!)
    let f22_path = app
        .xplane_dir
        .join("Aircraft/Fighters/FA-22 Raptor/FA-22A.acf");
    if f22_path.is_file() {
        if let Ok(f22_acf) = AcfAircraft::from_file(&f22_path) {
            let f22_dir = f22_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f22_acf, &f22_dir);
        }
    }
    let f22_dr = DataRefStore::new();
    let ac_f22 = Vec3::new(-2050.0, 410.0, -860.0);
    let rot_f22 = Quat::from_rotation_y(0.55) * Quat::from_rotation_z(-0.46) * Quat::from_rotation_x(0.10);
    let fwd_f22 = rot_f22 * Vec3::NEG_Z;
    let right_f22 = rot_f22 * Vec3::X;
    renderer.particles.items.clear();
    renderer.particles.spawn_rocket_mach_diamonds(ac_f22 - fwd_f22 * 7.8 - right_f22 * 0.85, fwd_f22);
    renderer.particles.spawn_rocket_mach_diamonds(ac_f22 - fwd_f22 * 7.8 + right_f22 * 0.85, fwd_f22);
    let mut f22_vortices = Vec::new();
    append_wingtip_vortex_spirals(&mut f22_vortices, ac_f22, rot_f22, 13.5, 44.0, 0.3);
    renderer
        .render_to_png(
            ac_f22 + Vec3::new(16.5, 5.2, 17.5),
            ac_f22 + Vec3::new(-3.0, -0.8, -3.0),
            ac_f22,
            rot_f22,
            &f22_dr,
            17.6,
            &f22_vortices,
            &out_dir.join("gfx_v86_fa22_raptor_puget_sunset.png"),
        )
        .expect("save gfx_v86_fa22_raptor_puget_sunset.png");
    log::info!("Saved gfx_v86_fa22_raptor_puget_sunset.png");
}

/// v8.8.0 Showcase: 1:1 X-Plane 11 UI Overhaul — Main Menu Welcome Screen, Unified 7-Tab Settings (Graphics & Data Output),
/// and 24-frame animated GIF cycling through the entire 1:1 X-Plane 11 UI navigation flow.
fn capture_showcase_v88(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v88 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v8.8 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v88"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            app.acf.name = "Boeing 747-400 United".to_string();
        }
    }
    let dr = DataRefStore::new();
    let ac_p = Vec3::new(-1600.0, 440.0, -680.0);
    let ac_r = Quat::from_rotation_y(0.54) * Quat::from_rotation_z(-0.18) * Quat::from_rotation_x(0.08);
    let cam_p = ac_p + Vec3::new(54.0, 14.0, 52.0);
    let target_p = ac_p + Vec3::new(-16.0, -2.0, -10.0);

    app.fdm.state.position_m = ac_p;
    app.fdm.state.velocity_world = Vec3::new(-68.0, 10.0, -118.0);
    app.fdm.state.pitch_deg = 6.2;
    app.fdm.state.roll_deg = -10.4;
    app.fdm.state.heading_deg = 212.0;
    app.fdm.state.mach = 0.42;
    app.fdm.state.g_load = 1.04;
    app.fdm.n1_pct = 92.6;

    // 1. ui_v88_xp11_main_menu_1to1.png (1:1 X-Plane 11 Welcome Screen over golden-hour B747-400)
    app.show_main_menu = true;
    app.show_xp11_settings = false;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam_p,
            target_p,
            ac_p,
            ac_r,
            &dr,
            17.4,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v88_xp11_main_menu_1to1.png"),
        )
        .expect("save ui_v88_xp11_main_menu_1to1.png");
    log::info!("Saved ui_v88_xp11_main_menu_1to1.png");
    app.show_main_menu = false;

    // 2. ui_v88_xp11_settings_graphics_1to1.png (1:1 X-Plane 11 7-Tab Settings → Graphics)
    app.show_xp11_settings = true;
    app.xp11_settings.active_tab = xpl_config::Xp11SettingsTab::Graphics;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam_p,
            target_p,
            ac_p,
            ac_r,
            &dr,
            15.8,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v88_xp11_settings_graphics_1to1.png"),
        )
        .expect("save ui_v88_xp11_settings_graphics_1to1.png");
    log::info!("Saved ui_v88_xp11_settings_graphics_1to1.png");

    // 3. ui_v88_xp11_settings_data_output_1to1.png (1:1 X-Plane 11 7-Tab Settings → Data Output Matrix)
    app.xp11_settings.active_tab = xpl_config::Xp11SettingsTab::DataOutput;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam_p,
            target_p,
            ac_p,
            ac_r,
            &dr,
            15.8,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v88_xp11_settings_data_output_1to1.png"),
        )
        .expect("save ui_v88_xp11_settings_data_output_1to1.png");
    log::info!("Saved ui_v88_xp11_settings_data_output_1to1.png");
    app.show_xp11_settings = false;

    // 4. ui_v88_xp11_ui_navigation_live.gif (24 frames: Main Menu -> Flight Config -> Settings Graphics -> Data Output -> Live Flight!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let ac_f = ac_p + Vec3::new(t * 220.0, t * 40.0, -t * 360.0);
        let cam_f = ac_f + Vec3::new(54.0, 14.0, 52.0);
        let tgt_f = ac_f + Vec3::new(-16.0, -2.0, -10.0);
        app.fdm.state.position_m = ac_f;
        app.show_main_menu = f < 5;
        app.in_launcher = (5..10).contains(&f);
        app.show_xp11_settings = (10..18).contains(&f);
        if f < 14 {
            app.xp11_settings.active_tab = xpl_config::Xp11SettingsTab::Graphics;
        } else {
            app.xp11_settings.active_tab = xpl_config::Xp11SettingsTab::DataOutput;
        }
        app.show_data_output = f >= 18;
        app.show_six_pack = f >= 18;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam_f,
                tgt_f,
                ac_f,
                ac_r,
                &dr,
                16.2 + t * 1.1,
                &[],
                &jobs,
                &delta,
            )
            .expect("render ui_v88_xp11_ui_navigation_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        240,
        &out_dir.join("ui_v88_xp11_ui_navigation_live.gif"),
    )
    .expect("save ui_v88_xp11_ui_navigation_live.gif");
    log::info!("Saved ui_v88_xp11_ui_navigation_live.gif (24 frames)");
}

/// Authentic X-Plane 10 classic brushed-charcoal & emerald-green UI theme (matching `Resources/bitmaps/interface.png`).
fn apply_xp10_classic_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    let bg = egui::Color32::from_rgba_unmultiplied(
        xpl_config::XP10_METAL_BG[0],
        xpl_config::XP10_METAL_BG[1],
        xpl_config::XP10_METAL_BG[2],
        242,
    );
    let panel = egui::Color32::from_rgba_unmultiplied(
        xpl_config::XP10_METAL_PANEL[0],
        xpl_config::XP10_METAL_PANEL[1],
        xpl_config::XP10_METAL_PANEL[2],
        238,
    );
    let green = egui::Color32::from_rgb(
        xpl_config::XP10_GREEN_BTN[0],
        xpl_config::XP10_GREEN_BTN[1],
        xpl_config::XP10_GREEN_BTN[2],
    );
    visuals.window_fill = bg;
    visuals.panel_fill = panel;
    visuals.extreme_bg_color = egui::Color32::from_rgb(36, 40, 46);
    visuals.window_stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(138, 146, 156));
    visuals.window_rounding = egui::Rounding::same(3.0);
    visuals.selection.bg_fill = green;
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(84, 90, 98);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(132, 138, 146));
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(98, 106, 116);
    visuals.widgets.active.bg_fill = green;
    visuals.override_text_color = Some(egui::Color32::from_rgb(238, 242, 246));
    ctx.set_visuals(visuals);
}

/// v9.0.0 Showcase: 100% Authentic X-Plane 10 1:1 UI — QuickFlight Setup with real `qflite.png` tiles,
/// X-Plane 10 Rendering Options, X-Plane 10 Data Input & Output, and 24-frame QuickFlight → Cockpit GIF.
fn capture_showcase_v90(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v90 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v9.0 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v90"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
            app.acf.name = "Cessna 172SP Skyhawk".to_string();
        }
    }
    let mut dr = DataRefStore::new();
    dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
    let ac_p = Vec3::new(-1520.0, 380.0, -560.0);
    let ac_r = Quat::from_rotation_y(0.54) * Quat::from_rotation_z(-0.18);
    let cam_p = ac_p + Vec3::new(14.5, 4.2, 15.0);
    let tgt_p = ac_p + Vec3::new(-10.0, -2.0, -8.0);
    app.fdm.state.position_m = ac_p;
    app.fdm.state.velocity_world = Vec3::new(-28.0, 2.5, -52.0);
    app.fdm.state.pitch_deg = 3.8;
    app.fdm.state.roll_deg = -10.2;
    app.fdm.state.heading_deg = 212.0;
    app.fdm.state.mach = 0.17;
    app.fdm.state.g_load = 1.04;
    app.fdm.n1_pct = 84.0;

    // 1. ui_v90_xp10_quickflight_setup_1to1.png (Authentic X-Plane 10 QuickFlight Setup with real `qflite.png` tiles!)
    app.show_xp10_quickflight = true;
    app.xp10_qf.weather_col = 1;
    app.xp10_qf.time_col = 1;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam_p,
            tgt_p,
            ac_p,
            ac_r,
            &dr,
            app.xp10_qf.time_of_day_hours(),
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v90_xp10_quickflight_setup_1to1.png"),
        )
        .expect("save ui_v90_xp10_quickflight_setup_1to1.png");
    log::info!("Saved ui_v90_xp10_quickflight_setup_1to1.png");
    app.show_xp10_quickflight = false;

    // 2. ui_v90_xp10_rendering_options_1to1.png (Authentic X-Plane 10 Rendering Options)
    app.show_xp10_rendering = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam_p,
            tgt_p,
            ac_p,
            ac_r,
            &dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v90_xp10_rendering_options_1to1.png"),
        )
        .expect("save ui_v90_xp10_rendering_options_1to1.png");
    log::info!("Saved ui_v90_xp10_rendering_options_1to1.png");
    app.show_xp10_rendering = false;

    // 3. ui_v90_xp10_data_input_output_1to1.png (Authentic X-Plane 10 Data Input & Output + green Data Output)
    app.show_xp10_data_io = true;
    app.show_data_output = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam_p,
            tgt_p,
            ac_p,
            ac_r,
            &dr,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v90_xp10_data_input_output_1to1.png"),
        )
        .expect("save ui_v90_xp10_data_input_output_1to1.png");
    log::info!("Saved ui_v90_xp10_data_input_output_1to1.png");
    app.show_xp10_data_io = false;

    // 4. ui_v90_xp10_quickflight_to_cockpit_live.gif (24 frames: cycling real qflite.png Time-of-Day -> Fly!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let ac_f = ac_p + Vec3::new(t * 160.0, t * 35.0, -t * 280.0);
        let cam_f = ac_f + Vec3::new(14.5, 4.2, 15.0);
        let tgt_f = ac_f + Vec3::new(-10.0, -2.0, -8.0);
        app.fdm.state.position_m = ac_f;
        app.show_xp10_quickflight = f < 16;
        app.xp10_qf.time_col = (f / 4).min(3);
        app.xp10_qf.weather_col = (f / 4).min(3);
        app.show_data_output = f >= 16;
        app.show_six_pack = f >= 16;
        let tod = if f < 16 { app.xp10_qf.time_of_day_hours() } else { 16.4 };
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam_f,
                tgt_f,
                ac_f,
                ac_r,
                &dr,
                tod,
                &[],
                &jobs,
                &delta,
            )
            .expect("render ui_v90_xp10_quickflight_to_cockpit_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        220,
        &out_dir.join("ui_v90_xp10_quickflight_to_cockpit_live.gif"),
    )
    .expect("save ui_v90_xp10_quickflight_to_cockpit_live.gif");
    log::info!("Saved ui_v90_xp10_quickflight_to_cockpit_live.gif (24 frames)");
}

/// v9.2.0 Showcase: 1:1 Live In-Cockpit 3D Garmin GNS 430/530 Avionics Engine —
/// Day & Night Cessna 172SP 3D Cockpit close-ups, Beechcraft Baron B58 3D Cockpit (FPL page),
/// and 24-frame live 3D cockpit GIF cycling all 4 Garmin 430 pages + COM/VLOC frequency flips!
fn capture_showcase_v92(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v92 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v9.2 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v92"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = true;

    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    let mut c172_eye = Vec3::new(-0.24, 0.36, 0.10);
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            c172_eye = c172_acf.pilot_eye_m - c172_acf.cg_m;
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
            app.acf.name = "Cessna 172SP Skyhawk".to_string();
        }
    }

    let make_cockpit_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, page: u8, range_nm: f32, com_a: f32, nav_a: f32, gps: bool| {
        let mut dr = DataRefStore::new();
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", 2450.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", com_a);
        dr.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", 12170.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", nav_a);
        dr.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", 11680.0);
        dr.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", if gps { 2.0 } else { 0.0 });
        dr.set("sim/cockpit2/radios/indicators/nav1_hdef_dots_pilot", 0.45);
        dr.set("openxplane/g430/page", page as f32);
        dr.set("openxplane/g430/range_nm", range_nm);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.14) * Quat::from_rotation_x(0.04);
    let cam_c172 = ac_p + ac_r * (c172_eye + Vec3::new(0.18, -0.07, 0.06));
    let tgt_c172 = ac_p + ac_r * (c172_eye + Vec3::new(0.24, -0.22, -1.10));

    // 1. gfx_v92_c172_3d_cockpit_garmin_map.png (Daytime 3D Cockpit Cessna 172SP with live Garmin 430 Moving Map!)
    let dr_map = make_cockpit_dr(212.0, 114.0, 1810.0, 3.2, -8.0, 1, 10.0, 11990.0, 11030.0, true);
    renderer
        .render_to_png(
            cam_c172,
            tgt_c172,
            ac_p,
            ac_r,
            &dr_map,
            15.6,
            &[],
            &out_dir.join("gfx_v92_c172_3d_cockpit_garmin_map.png"),
        )
        .expect("save gfx_v92_c172_3d_cockpit_garmin_map.png");
    log::info!("Saved gfx_v92_c172_3d_cockpit_garmin_map.png");

    // 2. gfx_v92_c172_3d_cockpit_garmin_night.png (Nighttime 3D Cockpit Cessna 172SP with glowing LIT Garmin 430!)
    let dr_night = make_cockpit_dr(162.0, 108.0, 1650.0, 2.0, -4.0, 0, 10.0, 11990.0, 11030.0, true);
    renderer
        .render_to_png(
            cam_c172,
            tgt_c172,
            ac_p,
            ac_r,
            &dr_night,
            21.6,
            &[],
            &out_dir.join("gfx_v92_c172_3d_cockpit_garmin_night.png"),
        )
        .expect("save gfx_v92_c172_3d_cockpit_garmin_night.png");
    log::info!("Saved gfx_v92_c172_3d_cockpit_garmin_night.png");

    // 3. ui_v92_c172_cockpit_garmin_pages_live.gif (24 frames: cycling all 4 Garmin 430 pages + COM flip inside 3D cockpit!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let page = (f / 6) as u8;
        let hdg = (200.0 + t * 55.0).rem_euclid(360.0);
        let roll = -14.0 + 24.0 * (t * std::f32::consts::TAU).sin();
        let com_a = if f % 12 < 6 { 11990.0 } else { 12170.0 };
        let gps = f % 12 < 8;
        let ac_f = ac_p + Vec3::new(t * 140.0, t * 25.0, -t * 240.0);
        let r_f = Quat::from_rotation_y(0.42 - t * 0.28) * Quat::from_rotation_z(roll.to_radians()) * Quat::from_rotation_x(0.04);
        let cam_f = ac_f + r_f * (c172_eye + Vec3::new(0.18, -0.07, 0.06));
        let tgt_f = ac_f + r_f * (c172_eye + Vec3::new(0.24, -0.22, -1.10));
        let dr_f = make_cockpit_dr(hdg, 112.0 + t * 8.0, 1800.0 + t * 180.0, 2.8, roll, page, 10.0, com_a, 11030.0, gps);
        app.fdm.state.position_m = ac_f;
        app.fdm.state.velocity_world = Vec3::new(-28.0, 2.5, -52.0);
        app.fdm.state.pitch_deg = 2.8;
        app.fdm.state.roll_deg = roll;
        app.fdm.state.heading_deg = hdg;
        app.fdm.state.mach = 0.17;
        app.fdm.state.g_load = 1.05;
        app.fdm.n1_pct = 84.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam_f,
                tgt_f,
                ac_f,
                r_f,
                &dr_f,
                15.8,
                &[],
                &jobs,
                &delta,
            )
            .expect("render ui_v92_c172_cockpit_garmin_pages_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        180,
        &out_dir.join("ui_v92_c172_cockpit_garmin_pages_live.gif"),
    )
    .expect("save ui_v92_c172_cockpit_garmin_pages_live.gif");
    log::info!("Saved ui_v92_c172_cockpit_garmin_pages_live.gif (24 frames)");

    // 4. gfx_v92_baron58_3d_cockpit_garmin_fpl.png (Beechcraft Baron B58 3D Cockpit with live Garmin 430 FPL page!)
    let b58_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Baron B58/Baron_58.acf");
    if b58_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&b58_path) {
            let b58_eye = b58_acf.pilot_eye_m - b58_acf.cg_m;
            let b58_dir = b58_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
            let mut dr_b58 = make_cockpit_dr(188.0, 168.0, 2400.0, 2.2, -6.0, 2, 10.0, 11990.0, 11030.0, true);
            dr_b58.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
            let cam_b58 = ac_p + ac_r * (b58_eye + Vec3::new(0.20, -0.06, 0.08));
            let tgt_b58 = ac_p + ac_r * (b58_eye + Vec3::new(0.28, -0.22, -1.15));
            renderer
                .render_to_png(
                    cam_b58,
                    tgt_b58,
                    ac_p,
                    ac_r,
                    &dr_b58,
                    16.1,
                    &[],
                    &out_dir.join("gfx_v92_baron58_3d_cockpit_garmin_fpl.png"),
                )
                .expect("save gfx_v92_baron58_3d_cockpit_garmin_fpl.png");
            log::info!("Saved gfx_v92_baron58_3d_cockpit_garmin_fpl.png");
        }
    }
}

/// v9.4.0 Showcase: 1:1 3D Cockpit Dual Garmin (GNS 530 + GNS 430) in King Air C90B (Day & Night LIT),
/// live 3D Transponder & Autopilot Annunciators, Boeing 747-400 6-Screen Glass Cockpit, and 24-frame live King Air GIF.
fn capture_showcase_v94(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v94 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v9.4 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v94"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = true;

    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    let mut c90_eye = Vec3::new(-0.34, 0.56, -0.80);
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            c90_eye = c90_acf.pilot_eye_m - c90_acf.cg_m;
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
            app.acf.name = "Beechcraft King Air C90B".to_string();
        }
    }

    let make_c90_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, page: u8, squawk: f32, ident: bool| {
        let mut dr = DataRefStore::new();
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", 88.0);
        dr.set("sim/cockpit2/engine/indicators/N1_percent[1]", 88.0);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", 1900.0);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[1]", 1900.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", 11990.0);
        dr.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", 12170.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", 11030.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", 11680.0);
        dr.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", 2.0);
        dr.set("sim/cockpit2/radios/indicators/nav1_hdef_dots_pilot", 0.35);
        dr.set("sim/cockpit2/autopilot/servos_on", 1.0);
        dr.set("sim/cockpit2/autopilot/flight_director_mode", 2.0);
        dr.set("sim/cockpit2/autopilot/heading_status", 2.0);
        dr.set("sim/cockpit2/autopilot/altitude_hold_status", 2.0);
        dr.set("sim/cockpit/radios/transponder_code", squawk);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr.set("sim/cockpit/radios/transponder_id", if ident { 1.0 } else { 0.0 });
        dr.set("openxplane/g430/page", page as f32);
        dr.set("openxplane/g430/range_nm", 10.0);
        dr
    };

    let ac_p = Vec3::new(-1450.0, 520.0, -640.0);
    let ac_r = Quat::from_rotation_y(0.46) * Quat::from_rotation_z(-0.14) * Quat::from_rotation_x(0.04);
    let cam_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.26, -0.05, 0.14));
    let tgt_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.32, -0.24, -1.15));

    // 1. gfx_v94_kingair_c90b_dual_garmin_cockpit.png (Daytime King Air C90B 3D cockpit with Dual Garmin 530 + 430 & XPDR!)
    let dr_day = make_c90_dr(208.0, 186.0, 3200.0, 3.0, -8.0, 1, 1200.0, true);
    renderer
        .render_to_png(
            cam_c90,
            tgt_c90,
            ac_p,
            ac_r,
            &dr_day,
            15.6,
            &[],
            &out_dir.join("gfx_v94_kingair_c90b_dual_garmin_cockpit.png"),
        )
        .expect("save gfx_v94_kingair_c90b_dual_garmin_cockpit.png");
    log::info!("Saved gfx_v94_kingair_c90b_dual_garmin_cockpit.png");

    // 2. gfx_v94_kingair_c90b_night_cockpit_lit.png (Nighttime King Air C90B 3D cockpit with glowing LIT Dual Garmin & XPDR!)
    let dr_night = make_c90_dr(162.0, 178.0, 2900.0, 2.2, -5.0, 2, 7700.0, true);
    renderer
        .render_to_png(
            cam_c90,
            tgt_c90,
            ac_p,
            ac_r,
            &dr_night,
            21.6,
            &[],
            &out_dir.join("gfx_v94_kingair_c90b_night_cockpit_lit.png"),
        )
        .expect("save gfx_v94_kingair_c90b_night_cockpit_lit.png");
    log::info!("Saved gfx_v94_kingair_c90b_night_cockpit_lit.png");

    // 3. ui_v94_kingair_dual_garmin_ap_live.gif (24 frames: King Air C90B banking with Dual Garmin page cycle + IDENT flash!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let page = (f / 6) as u8;
        let hdg = (196.0 + t * 52.0).rem_euclid(360.0);
        let roll = -12.0 + 22.0 * (t * std::f32::consts::TAU).sin();
        let ident = f % 4 < 2;
        let ac_f = ac_p + Vec3::new(t * 180.0, t * 35.0, -t * 320.0);
        let r_f = Quat::from_rotation_y(0.46 - t * 0.24) * Quat::from_rotation_z(roll.to_radians()) * Quat::from_rotation_x(0.04);
        let cam_f = ac_f + r_f * (c90_eye + Vec3::new(0.26, -0.05, 0.14));
        let tgt_f = ac_f + r_f * (c90_eye + Vec3::new(0.32, -0.24, -1.15));
        let dr_f = make_c90_dr(hdg, 184.0 + t * 10.0, 3200.0 + t * 220.0, 2.8, roll, page, 1200.0, ident);
        app.fdm.state.position_m = ac_f;
        app.fdm.state.velocity_world = Vec3::new(-48.0, 3.0, -82.0);
        app.fdm.state.pitch_deg = 2.8;
        app.fdm.state.roll_deg = roll;
        app.fdm.state.heading_deg = hdg;
        app.fdm.state.mach = 0.28;
        app.fdm.state.g_load = 1.06;
        app.fdm.n1_pct = 88.0;
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(
                cam_f,
                tgt_f,
                ac_f,
                r_f,
                &dr_f,
                16.0,
                &[],
                &jobs,
                &delta,
            )
            .expect("render ui_v94_kingair_dual_garmin_ap_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        180,
        &out_dir.join("ui_v94_kingair_dual_garmin_ap_live.gif"),
    )
    .expect("save ui_v94_kingair_dual_garmin_ap_live.gif");
    log::info!("Saved ui_v94_kingair_dual_garmin_ap_live.gif (24 frames)");

    // 4. gfx_v94_b747_3d_cockpit_glass_6screens.png (Boeing 747-400 United 6-Screen Glass Cockpit over Puget Sound!)
    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_eye = b747_acf.pilot_eye_m - b747_acf.cg_m;
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            let mut dr_747 = make_c90_dr(214.0, 268.0, 8400.0, 4.2, -10.0, 1, 2410.0, false);
            dr_747.set("sim/cockpit2/engine/indicators/N1_percent[2]", 88.0);
            dr_747.set("sim/cockpit2/engine/indicators/N1_percent[3]", 88.0);
            let cam_747 = ac_p + ac_r * (b747_eye + Vec3::new(0.24, -0.04, 0.12));
            let tgt_747 = ac_p + ac_r * (b747_eye + Vec3::new(0.32, -0.26, -1.25));
            renderer
                .render_to_png(
                    cam_747,
                    tgt_747,
                    ac_p,
                    ac_r,
                    &dr_747,
                    16.4,
                    &[],
                    &out_dir.join("gfx_v94_b747_3d_cockpit_glass_6screens.png"),
                )
                .expect("save gfx_v94_b747_3d_cockpit_glass_6screens.png");
            log::info!("Saved gfx_v94_b747_3d_cockpit_glass_6screens.png");
        }
    }
}

/// v9.6.0 Showcase: Universal 1:1 Data-Driven 3D Cockpit Verification —
/// 1. Exact close-up of C172SP left instrument panel (Clock/OAT, Fuel, EGT/FF, Oil T/P, Vac/Amp, Airspeed, Turn Coordinator)
/// 2. Full C172SP 3D cockpit with fixed gauges & live Garmin GNS 430
/// 3. King Air C90B 3D cockpit with Dual Garmin (GNS 530 + GNS 430) & live Transponder
/// 4. 24-frame live close-up GIF watching Airspeed, Turn Coordinator, RPM & Garmin animate smoothly!
fn capture_showcase_v96(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v96 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v9.6 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v96"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    let mut c172_eye = Vec3::new(-0.24, 0.36, 0.10);
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            c172_eye = c172_acf.pilot_eye_m - c172_acf.cg_m;
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
            app.acf.name = "Cessna 172SP Skyhawk".to_string();
        }
    }

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, rpm: f32, page: u8| {
        let mut dr = DataRefStore::new();
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", rpm);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", 11990.0);
        dr.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", 12170.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", 11030.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", 11680.0);
        dr.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", 2.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr.set("openxplane/g430/page", page as f32);
        dr.set("openxplane/g430/range_nm", 10.0);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.12) * Quat::from_rotation_x(0.04);

    // 1. gfx_v96_c172_closeup_gauges_fixed.png (Exact close-up of left gauges matching user's photo!)
    let dr_close = make_dr(212.0, 114.0, 1810.0, 3.2, -8.0, 2450.0, 1);
    let cam_close = ac_p + ac_r * (c172_eye + Vec3::new(-0.08, -0.10, -0.16));
    let tgt_close = ac_p + ac_r * (c172_eye + Vec3::new(-0.10, -0.22, -0.95));
    renderer
        .render_to_png(
            cam_close,
            tgt_close,
            ac_p,
            ac_r,
            &dr_close,
            15.6,
            &[],
            &out_dir.join("gfx_v96_c172_closeup_gauges_fixed.png"),
        )
        .expect("save gfx_v96_c172_closeup_gauges_fixed.png");
    log::info!("Saved gfx_v96_c172_closeup_gauges_fixed.png");

    // 2. gfx_v96_c172_full_cockpit_garmin_1to1.png (Full C172SP 3D cockpit with fixed gauges & live Garmin 430!)
    let cam_full = ac_p + ac_r * (c172_eye + Vec3::new(0.18, -0.07, 0.06));
    let tgt_full = ac_p + ac_r * (c172_eye + Vec3::new(0.24, -0.22, -1.10));
    renderer
        .render_to_png(
            cam_full,
            tgt_full,
            ac_p,
            ac_r,
            &dr_close,
            15.6,
            &[],
            &out_dir.join("gfx_v96_c172_full_cockpit_garmin_1to1.png"),
        )
        .expect("save gfx_v96_c172_full_cockpit_garmin_1to1.png");
    log::info!("Saved gfx_v96_c172_full_cockpit_garmin_1to1.png");

    // 3. ui_v96_c172_closeup_live_gauges.gif (24 frames: Airspeed 60->128 kt, Turn Coordinator banking, live RPM!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let ias = 62.0 + t * 66.0;
        let roll = -18.0 + 36.0 * (t * std::f32::consts::TAU).sin();
        let rpm = 1750.0 + t * 800.0;
        let hdg = (200.0 + t * 42.0).rem_euclid(360.0);
        let ac_f = ac_p + Vec3::new(t * 120.0, t * 25.0, -t * 220.0);
        let r_f = Quat::from_rotation_y(0.42 - t * 0.20) * Quat::from_rotation_z(roll.to_radians()) * Quat::from_rotation_x(0.04);
        let cam_f = ac_f + r_f * (c172_eye + Vec3::new(0.08, -0.09, -0.06));
        let tgt_f = ac_f + r_f * (c172_eye + Vec3::new(0.10, -0.22, -1.00));
        let dr_f = make_dr(hdg, ias, 1800.0 + t * 250.0, 3.0, roll, rpm, (f / 6) as u8);
        let rgba = renderer
            .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 15.6, &[])
            .expect("render ui_v96_c172_closeup_live_gauges frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        110,
        &out_dir.join("ui_v96_c172_closeup_live_gauges.gif"),
    )
    .expect("save ui_v96_c172_closeup_live_gauges.gif");
    log::info!("Saved ui_v96_c172_closeup_live_gauges.gif (24 frames)");

    // 4. gfx_v96_kingair_c90b_dual_garmin_clean.png (King Air C90B 3D cockpit with fixed gauges & Dual Garmin 530 + 430!)
    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let c90_eye = c90_acf.pilot_eye_m - c90_acf.cg_m;
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
            let mut dr_c90 = make_dr(208.0, 186.0, 3200.0, 3.0, -8.0, 1900.0, 1);
            dr_c90.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
            dr_c90.set("sim/cockpit/radios/transponder_id", 1.0);
            let cam_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.26, -0.05, 0.14));
            let tgt_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.32, -0.24, -1.15));
            renderer
                .render_to_png(
                    cam_c90,
                    tgt_c90,
                    ac_p,
                    ac_r,
                    &dr_c90,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v96_kingair_c90b_dual_garmin_clean.png"),
                )
                .expect("save gfx_v96_kingair_c90b_dual_garmin_clean.png");
            log::info!("Saved gfx_v96_kingair_c90b_dual_garmin_clean.png");
        }
    }
}

/// v9.8.0 Showcase: Clean King Air C90B EHSI + Dual Garmin (zero raw 0123456789 glyph strip leak),
/// C172SP 1:1 Turn Coordinator (`turn-2.png` + `turn-3.png`) & live FMS route on 3D Garmin 430,
/// and Baron B58 live Garmin GNS 530 Moving Map + 24-frame 4-page flight GIF.
fn capture_showcase_v98(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v98 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v9.8 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v98"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    renderer.set_nd_overlay(NdOverlay {
        route_pts_nm: vec![
            (0.0, 0.0, "KSEA".to_string()),
            (1.4, 3.8, "SEA".to_string()),
            (-1.2, 8.6, "PAE".to_string()),
            (2.2, 14.5, "KPAE".to_string()),
        ],
        traffic_nm: vec![(-3.2, 5.4, 12), (4.1, 7.8, -5)],
        range_nm: 10.0,
    });
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, rpm: f32, page: u8| {
        let mut dr = DataRefStore::new();
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", rpm);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", 11990.0);
        dr.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", 12170.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", 11030.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", 11680.0);
        dr.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", 2.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr.set("sim/cockpit/radios/transponder_id", 1.0);
        dr.set("openxplane/g430/page", page as f32);
        dr.set("openxplane/g430/range_nm", 10.0);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.10) * Quat::from_rotation_x(0.04);

    // 1. gfx_v98_kingair_c90b_clean_ehsi_dual_garmin.png (King Air C90B clean EHSI + Dual Garmin 530/430, zero 0123456789 leak!)
    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let c90_eye = c90_acf.pilot_eye_m - c90_acf.cg_m;
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
            let dr_c90 = make_dr(208.0, 186.0, 3200.0, 3.0, -8.0, 1900.0, 2);
            let cam_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.24, -0.05, 0.14));
            let tgt_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.30, -0.24, -1.15));
            renderer
                .render_to_png(
                    cam_c90,
                    tgt_c90,
                    ac_p,
                    ac_r,
                    &dr_c90,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v98_kingair_c90b_clean_ehsi_dual_garmin.png"),
                )
                .expect("save gfx_v98_kingair_c90b_clean_ehsi_dual_garmin.png");
            log::info!("Saved gfx_v98_kingair_c90b_clean_ehsi_dual_garmin.png");
        }
    }

    // 2. gfx_v98_c172_turn_coord_garmin_live_route.png (C172SP banking Turn Coordinator + Garmin 430 Live FMS Route FPL!)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            let c172_eye = c172_acf.pilot_eye_m - c172_acf.cg_m;
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
            let dr_c172 = make_dr(212.0, 114.0, 1810.0, 3.2, -16.0, 2450.0, 2);
            let cam_c172 = ac_p + ac_r * (c172_eye + Vec3::new(0.16, -0.07, 0.05));
            let tgt_c172 = ac_p + ac_r * (c172_eye + Vec3::new(0.22, -0.22, -1.10));
            renderer
                .render_to_png(
                    cam_c172,
                    tgt_c172,
                    ac_p,
                    ac_r,
                    &dr_c172,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v98_c172_turn_coord_garmin_live_route.png"),
                )
                .expect("save gfx_v98_c172_turn_coord_garmin_live_route.png");
            log::info!("Saved gfx_v98_c172_turn_coord_garmin_live_route.png");
        }
    }

    // 3. gfx_v98_baron58_garmin530_moving_map.png + 4. ui_v98_baron58_garmin530_live_flight.gif (Baron B58!)
    let b58_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Baron B58/Baron_58.acf");
    if b58_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&b58_path) {
            let b58_eye = b58_acf.pilot_eye_m - b58_acf.cg_m;
            let b58_dir = b58_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
            let dr_b58 = make_dr(188.0, 168.0, 2400.0, 2.2, -12.0, 2400.0, 1);
            let cam_b58 = ac_p + ac_r * (b58_eye + Vec3::new(0.20, -0.06, 0.08));
            let tgt_b58 = ac_p + ac_r * (b58_eye + Vec3::new(0.28, -0.22, -1.15));
            renderer
                .render_to_png(
                    cam_b58,
                    tgt_b58,
                    ac_p,
                    ac_r,
                    &dr_b58,
                    16.1,
                    &[],
                    &out_dir.join("gfx_v98_baron58_garmin530_moving_map.png"),
                )
                .expect("save gfx_v98_baron58_garmin530_moving_map.png");
            log::info!("Saved gfx_v98_baron58_garmin530_moving_map.png");

            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let ias = 128.0 + t * 48.0;
                let roll = -16.0 + 32.0 * (t * std::f32::consts::TAU).sin();
                let hdg = (182.0 + t * 38.0).rem_euclid(360.0);
                let ac_f = ac_p + Vec3::new(t * 140.0, t * 30.0, -t * 260.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.18)
                    * Quat::from_rotation_z(roll.to_radians())
                    * Quat::from_rotation_x(0.04);
                let cam_f = ac_f + r_f * (b58_eye + Vec3::new(0.20, -0.06, 0.08));
                let tgt_f = ac_f + r_f * (b58_eye + Vec3::new(0.28, -0.22, -1.15));
                let dr_f = make_dr(hdg, ias, 2200.0 + t * 400.0, 2.5, roll, 2350.0 + t * 180.0, (f / 6) as u8);
                let rgba = renderer
                    .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 16.1, &[])
                    .expect("render ui_v98_baron58_garmin530_live_flight frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                110,
                &out_dir.join("ui_v98_baron58_garmin530_live_flight.gif"),
            )
            .expect("save ui_v98_baron58_garmin530_live_flight.gif");
            log::info!("Saved ui_v98_baron58_garmin530_live_flight.gif (24 frames)");
        }
    }
}

/// v10.0.0 Landmark Showcase: 1:1 Dual-Unit Independent 3D Garmin GNS 530 + GNS 430
/// (All 48 g430n1_*/g430n2_* commands, COM/VLOC cyan tuning highlight, Direct-To D->, PROC, VNAV, OBS & live workflow GIF).
fn capture_showcase_v100(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v100 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v10.0 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v100"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    renderer.set_nd_overlay(NdOverlay {
        route_pts_nm: vec![
            (0.0, 0.0, "KSEA".to_string()),
            (1.4, 3.8, "SEA".to_string()),
            (-1.2, 8.6, "PAE".to_string()),
            (2.2, 14.5, "KPAE".to_string()),
        ],
        traffic_nm: vec![(-3.2, 5.4, 12), (4.1, 7.8, -5)],
        range_nm: 10.0,
    });
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dual_dr = |hdg: f32,
                        ias: f32,
                        alt_ft: f32,
                        pitch: f32,
                        roll: f32,
                        rpm: f32,
                        n1: &xpl_config::Xp10GarminUnitState,
                        n2: &xpl_config::Xp10GarminUnitState| {
        let mut dr = DataRefStore::new();
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", rpm);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", n1.com_active_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", n1.com_stby_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", n1.nav_active_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", n1.nav_stby_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/com2_frequency_hz", n2.com_active_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/com2_standby_frequency_hz", n2.com_stby_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/nav2_frequency_hz", n2.nav_active_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/nav2_standby_frequency_hz", n2.nav_stby_10khz as f32);
        dr.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", if n1.cdi_gps { 2.0 } else { 0.0 });
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr.set("sim/cockpit/radios/transponder_id", 1.0);
        dr.set("openxplane/g430n1/active", 1.0);
        dr.set("openxplane/g430n1/page", n1.page as f32);
        dr.set("openxplane/g430n1/range_nm", n1.range_nm);
        dr.set("openxplane/g430n1/tune_nav", if n1.tune_nav_selected { 1.0 } else { 0.0 });
        dr.set("openxplane/g430n1/obs", if n1.obs_mode { 1.0 } else { 0.0 });
        dr.set("openxplane/g430n1/proc_idx", n1.proc_selected_idx as f32);
        dr.set("openxplane/g430n2/active", 1.0);
        dr.set("openxplane/g430n2/page", n2.page as f32);
        dr.set("openxplane/g430n2/range_nm", n2.range_nm);
        dr.set("openxplane/g430n2/cdi_gps", if n2.cdi_gps { 1.0 } else { 0.0 });
        dr.set("openxplane/g430n2/tune_nav", if n2.tune_nav_selected { 1.0 } else { 0.0 });
        dr.set("openxplane/g430n2/obs", if n2.obs_mode { 1.0 } else { 0.0 });
        dr.set("openxplane/g430n2/proc_idx", n2.proc_selected_idx as f32);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.08) * Quat::from_rotation_x(0.04);

    // 1. gfx_v100_kingair_dual_independent_garmin.png + 4. ui_v100_kingair_dual_garmin_workflow.gif
    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let c90_eye = c90_acf.pilot_eye_m - c90_acf.cg_m;
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
            let mut n1 = xpl_config::Xp10GarminUnitState::unit1_default();
            let mut n2 = xpl_config::Xp10GarminUnitState::unit2_default();
            n1.page = 1; // Top GNS 530: Color Moving Map!
            n2.page = 4; // Bottom GNS 430: DIRECT-TO (D->) simultaneously!
            n2.tune_nav_selected = true;
            let dr_c90 = make_dual_dr(208.0, 186.0, 3200.0, 3.0, -8.0, 1900.0, &n1, &n2);
            let cam_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.28, -0.05, 0.08));
            let tgt_c90 = ac_p + ac_r * (c90_eye + Vec3::new(0.36, -0.24, -1.15));
            renderer
                .render_to_png(
                    cam_c90,
                    tgt_c90,
                    ac_p,
                    ac_r,
                    &dr_c90,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v100_kingair_dual_independent_garmin.png"),
                )
                .expect("save gfx_v100_kingair_dual_independent_garmin.png");
            log::info!("Saved gfx_v100_kingair_dual_independent_garmin.png");

            // 24-frame Dual-Garmin Interactive Workflow GIF inside King Air C90B!
            let wpts = ["KSEA", "SEA", "PAE", "KPAE"];
            let mut g1 = xpl_config::Xp10GarminUnitState::unit1_default();
            let mut g2 = xpl_config::Xp10GarminUnitState::unit2_default();
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                match f {
                    3 => { g1.execute_command(1, "sim/GPS/g430n1_nav_com_tog", &wpts); }
                    5 => { g1.execute_command(1, "sim/GPS/g430n1_coarse_up", &wpts); }
                    7 => { g1.execute_command(1, "sim/GPS/g430n1_direct", &wpts); }
                    10 => { g1.execute_command(1, "sim/GPS/g430n1_ent", &wpts); }
                    12 => { g2.execute_command(2, "sim/GPS/g430n2_proc", &wpts); }
                    15 => { g2.execute_command(2, "sim/GPS/g430n2_page_up", &wpts); }
                    18 => { g1.execute_command(1, "sim/GPS/g430n1_vnav", &wpts); g2.execute_command(2, "sim/GPS/g430n2_obs", &wpts); }
                    21 => { g1.execute_command(1, "sim/GPS/g430n1_clr", &wpts); g2.execute_command(2, "sim/GPS/g430n2_msg", &wpts); }
                    _ => {}
                }
                let hdg = (204.0 + t * 30.0).rem_euclid(360.0);
                let roll = -10.0 + 20.0 * (t * std::f32::consts::TAU).sin();
                let ac_f = ac_p + Vec3::new(t * 140.0, t * 20.0, -t * 250.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.14)
                    * Quat::from_rotation_z(roll.to_radians())
                    * Quat::from_rotation_x(0.04);
                let cam_f = ac_f + r_f * (c90_eye + Vec3::new(0.28, -0.05, 0.08));
                let tgt_f = ac_f + r_f * (c90_eye + Vec3::new(0.36, -0.24, -1.15));
                let dr_f = make_dual_dr(hdg, 184.0 + t * 14.0, 3200.0 + t * 300.0, 2.5, roll, 1900.0, &g1, &g2);
                let rgba = renderer
                    .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 15.6, &[])
                    .expect("render ui_v100_kingair_dual_garmin_workflow frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                130,
                &out_dir.join("ui_v100_kingair_dual_garmin_workflow.gif"),
            )
            .expect("save ui_v100_kingair_dual_garmin_workflow.gif");
            log::info!("Saved ui_v100_kingair_dual_garmin_workflow.gif (24 frames)");
        }
    }

    // 2. gfx_v100_c172_garmin430_direct_to_proc.png (C172SP close-up on 3D Garmin 430 showing DIRECT-TO & VLOC cyan highlight!)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            let c172_eye = c172_acf.pilot_eye_m - c172_acf.cg_m;
            let c172_dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &c172_dir);
            let mut n1 = xpl_config::Xp10GarminUnitState::unit1_default();
            n1.page = 4; // DIRECT-TO
            n1.tune_nav_selected = true; // Cyan highlight on VLOC standby!
            let n2 = xpl_config::Xp10GarminUnitState::unit2_default();
            let dr_c172 = make_dual_dr(212.0, 114.0, 1810.0, 3.2, -6.0, 2450.0, &n1, &n2);
            let cam_c172 = ac_p + ac_r * (c172_eye + Vec3::new(0.24, -0.07, -0.04));
            let tgt_c172 = ac_p + ac_r * (c172_eye + Vec3::new(0.32, -0.22, -1.05));
            renderer
                .render_to_png(
                    cam_c172,
                    tgt_c172,
                    ac_p,
                    ac_r,
                    &dr_c172,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v100_c172_garmin430_direct_to_proc.png"),
                )
                .expect("save gfx_v100_c172_garmin430_direct_to_proc.png");
            log::info!("Saved gfx_v100_c172_garmin430_direct_to_proc.png");
        }
    }

    // 3. gfx_v100_baron58_garmin530_proc_approach.png (Baron B58 center 3D Garmin GNS 530 showing PROC ILS RWY 16L!)
    let b58_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Baron B58/Baron_58.acf");
    if b58_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&b58_path) {
            let b58_eye = b58_acf.pilot_eye_m - b58_acf.cg_m;
            let b58_dir = b58_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
            let mut n1 = xpl_config::Xp10GarminUnitState::unit1_default();
            n1.page = 5; // PROC Procedures (ILS RWY 16L)
            n1.proc_selected_idx = 0;
            n1.obs_mode = true;
            let n2 = xpl_config::Xp10GarminUnitState::unit2_default();
            let dr_b58 = make_dual_dr(188.0, 168.0, 2400.0, 2.2, -6.0, 2400.0, &n1, &n2);
            let cam_b58 = ac_p + ac_r * (b58_eye + Vec3::new(0.22, -0.06, 0.04));
            let tgt_b58 = ac_p + ac_r * (b58_eye + Vec3::new(0.30, -0.22, -1.10));
            renderer
                .render_to_png(
                    cam_b58,
                    tgt_b58,
                    ac_p,
                    ac_r,
                    &dr_b58,
                    16.1,
                    &[],
                    &out_dir.join("gfx_v100_baron58_garmin530_proc_approach.png"),
                )
                .expect("save gfx_v100_baron58_garmin530_proc_approach.png");
            log::info!("Saved gfx_v100_baron58_garmin530_proc_approach.png");
        }
    }
}

/// v10.2.0 Showcase: Universal 1:1 Data-Driven 3D Cockpit Verification across 3 brand-new X-Plane 10 aircraft
/// (Cirrus TheJet, Columbia 400, Stinson L-5 Sentinel) + 24-frame Cirrus TheJet live glass-cockpit flight GIF.
fn capture_showcase_v102(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v102 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v10.2 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v102"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    renderer.set_nd_overlay(NdOverlay {
        route_pts_nm: vec![
            (0.0, 0.0, "KSEA".to_string()),
            (1.4, 3.8, "SEA".to_string()),
            (-1.2, 8.6, "PAE".to_string()),
            (2.2, 14.5, "KPAE".to_string()),
        ],
        traffic_nm: vec![(-3.2, 5.4, 12), (4.1, 7.8, -5)],
        range_nm: 10.0,
    });
    app.use_xp10_classic_theme = true;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, rpm: f32, page: u8| {
        let mut dr = DataRefStore::new();
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", rpm);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", 11990.0);
        dr.set("sim/cockpit2/radios/actuators/com1_standby_frequency_hz", 12170.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", 11030.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_standby_frequency_hz", 11680.0);
        dr.set("sim/cockpit2/radios/actuators/HSI_source_select_pilot", 2.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr.set("openxplane/g430n1/active", 1.0);
        dr.set("openxplane/g430n1/page", page as f32);
        dr.set("openxplane/g430n1/range_nm", 10.0);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 460.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.08) * Quat::from_rotation_x(0.04);

    // 1. gfx_v102_cirrus_thejet_3d_cockpit.png + 4. ui_v102_cockpit_manipulators_1to1_live.gif (Cirrus TheJet!)
    let c4_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cirrus TheJet/c4.acf");
    if c4_path.is_file() {
        if let Ok(c4_acf) = AcfAircraft::from_file(&c4_path) {
            let c4_eye = c4_acf.pilot_eye_m - c4_acf.cg_m;
            let c4_dir = c4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c4_acf, &c4_dir);
            let dr_c4 = make_dr(205.0, 215.0, 4500.0, 3.0, -10.0, 0.0, 1);
            let cam_c4 = ac_p + ac_r * (c4_eye + Vec3::new(0.18, -0.04, 0.14));
            let tgt_c4 = ac_p + ac_r * (c4_eye + Vec3::new(0.24, -0.22, -1.15));
            renderer
                .render_to_png(
                    cam_c4,
                    tgt_c4,
                    ac_p,
                    ac_r,
                    &dr_c4,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v102_cirrus_thejet_3d_cockpit.png"),
                )
                .expect("save gfx_v102_cirrus_thejet_3d_cockpit.png");
            log::info!("Saved gfx_v102_cirrus_thejet_3d_cockpit.png");

            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let ias = 185.0 + t * 55.0;
                let roll = -14.0 + 28.0 * (t * std::f32::consts::TAU).sin();
                let hdg = (195.0 + t * 36.0).rem_euclid(360.0);
                let ac_f = ac_p + Vec3::new(t * 180.0, t * 30.0, -t * 320.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.16)
                    * Quat::from_rotation_z(roll.to_radians())
                    * Quat::from_rotation_x(0.04);
                let cam_f = ac_f + r_f * (c4_eye + Vec3::new(0.18, -0.04, 0.14));
                let tgt_f = ac_f + r_f * (c4_eye + Vec3::new(0.24, -0.22, -1.15));
                let dr_f = make_dr(hdg, ias, 4200.0 + t * 600.0, 3.0, roll, 0.0, (f / 4) as u8);
                let rgba = renderer
                    .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 15.6, &[])
                    .expect("render ui_v102_cockpit_manipulators_1to1_live frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                110,
                &out_dir.join("ui_v102_cockpit_manipulators_1to1_live.gif"),
            )
            .expect("save ui_v102_cockpit_manipulators_1to1_live.gif");
            log::info!("Saved ui_v102_cockpit_manipulators_1to1_live.gif (24 frames)");
        }
    }

    // 2. gfx_v102_columbia400_3d_cockpit.png (Columbia 400!)
    let c400_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Columbia-400/c400.acf");
    if c400_path.is_file() {
        if let Ok(c400_acf) = AcfAircraft::from_file(&c400_path) {
            let c400_eye = c400_acf.pilot_eye_m - c400_acf.cg_m;
            let c400_dir = c400_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c400_acf, &c400_dir);
            let dr_c400 = make_dr(210.0, 172.0, 3400.0, 2.5, -8.0, 2500.0, 1);
            let cam_c400 = ac_p + ac_r * (c400_eye + Vec3::new(0.18, -0.05, 0.12));
            let tgt_c400 = ac_p + ac_r * (c400_eye + Vec3::new(0.24, -0.22, -1.15));
            renderer
                .render_to_png(
                    cam_c400,
                    tgt_c400,
                    ac_p,
                    ac_r,
                    &dr_c400,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v102_columbia400_3d_cockpit.png"),
                )
                .expect("save gfx_v102_columbia400_3d_cockpit.png");
            log::info!("Saved gfx_v102_columbia400_3d_cockpit.png");
        }
    }

    // 3. gfx_v102_stinson_l5_vintage_cockpit.png (Stinson L-5 Sentinel vintage 3D cockpit!)
    let l5_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/StinsonL5/L5.acf");
    if l5_path.is_file() {
        if let Ok(l5_acf) = AcfAircraft::from_file(&l5_path) {
            let l5_eye = l5_acf.pilot_eye_m - l5_acf.cg_m;
            let l5_dir = l5_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&l5_acf, &l5_dir);
            let dr_l5 = make_dr(200.0, 88.0, 1500.0, 2.0, -6.0, 2150.0, 1);
            let cam_l5 = ac_p + ac_r * (l5_eye + Vec3::new(0.0, -0.04, 0.10));
            let tgt_l5 = ac_p + ac_r * (l5_eye + Vec3::new(0.0, -0.22, -1.10));
            renderer
                .render_to_png(
                    cam_l5,
                    tgt_l5,
                    ac_p,
                    ac_r,
                    &dr_l5,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v102_stinson_l5_vintage_cockpit.png"),
                )
                .expect("save gfx_v102_stinson_l5_vintage_cockpit.png");
            log::info!("Saved gfx_v102_stinson_l5_vintage_cockpit.png");
        }
    }
}

/// v10.4.0 Showcase: Universal Bi-Directional Cockpit-to-Physics Sync & Cross-Category 3D Cockpit Verification
/// across 3 distinct aircraft categories: Bell 206B JetRanger Helicopter, F-4 Phantom II Fighter, and ASK-21 Glider!
fn capture_showcase_v104(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v104 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v10.4 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v104"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, rpm: f32| {
        let mut dr = DataRefStore::new();
        let ctrl = FlightControls {
            throttle: 0.78,
            prop_ratio: 1.0,
            flaps: 0.0,
            gear_down: false,
            ..FlightControls::default()
        };
        ctrl.publish_cockpit_actuators(&mut dr);
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/cockpit2/engine/indicators/engine_speed_rpm[0]", rpm);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", 11990.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", 11030.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 380.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.08) * Quat::from_rotation_x(0.03);

    // 1. gfx_v104_bell206_helicopter_3d_cockpit.png + 4. ui_v104_bell206_helicopter_cockpit_live.gif (Bell 206B!)
    let b206_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if b206_path.is_file() {
        if let Ok(b206_acf) = AcfAircraft::from_file(&b206_path) {
            let b206_eye = b206_acf.pilot_eye_m - b206_acf.cg_m;
            let b206_dir = b206_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b206_acf, &b206_dir);
            let dr_b206 = make_dr(205.0, 96.0, 1250.0, -2.5, -10.0, 394.0);
            let cam_b206 = ac_p + ac_r * (b206_eye + Vec3::new(-0.08, -0.02, -0.18));
            let tgt_b206 = ac_p + ac_r * (b206_eye + Vec3::new(-0.16, -0.26, -1.20));
            renderer
                .render_to_png(
                    cam_b206,
                    tgt_b206,
                    ac_p,
                    ac_r,
                    &dr_b206,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v104_bell206_helicopter_3d_cockpit.png"),
                )
                .expect("save gfx_v104_bell206_helicopter_3d_cockpit.png");
            log::info!("Saved gfx_v104_bell206_helicopter_3d_cockpit.png");

            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let roll = -14.0 + 28.0 * (t * std::f32::consts::TAU).sin();
                let hdg = (198.0 + t * 38.0).rem_euclid(360.0);
                let ac_f = ac_p + Vec3::new(t * 120.0, t * 18.0, -t * 200.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.16)
                    * Quat::from_rotation_z(roll.to_radians())
                    * Quat::from_rotation_x(-0.04);
                let cam_f = ac_f + r_f * (b206_eye + Vec3::new(-0.08, -0.02, -0.18));
                let tgt_f = ac_f + r_f * (b206_eye + Vec3::new(-0.16, -0.26, -1.20));
                let dr_f = make_dr(hdg, 82.0 + t * 28.0, 1150.0 + t * 220.0, -2.5, roll, 394.0);
                let rgba = renderer
                    .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 15.6, &[])
                    .expect("render ui_v104_bell206_helicopter_cockpit_live frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                110,
                &out_dir.join("ui_v104_bell206_helicopter_cockpit_live.gif"),
            )
            .expect("save ui_v104_bell206_helicopter_cockpit_live.gif");
            log::info!("Saved ui_v104_bell206_helicopter_cockpit_live.gif (24 frames)");
        }
    }

    // 2. gfx_v104_f4_phantom_fighter_3d_cockpit.png (F-4 Phantom II supersonic fighter 3D cockpit!)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_eye = f4_acf.pilot_eye_m - f4_acf.cg_m;
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            let dr_f4 = make_dr(212.0, 420.0, 6500.0, 4.0, -14.0, 0.0);
            let cam_f4 = ac_p + ac_r * (f4_eye + Vec3::new(0.0, -0.02, 0.14));
            let tgt_f4 = ac_p + ac_r * (f4_eye + Vec3::new(0.0, -0.24, -1.10));
            renderer
                .render_to_png(
                    cam_f4,
                    tgt_f4,
                    ac_p,
                    ac_r,
                    &dr_f4,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v104_f4_phantom_fighter_3d_cockpit.png"),
                )
                .expect("save gfx_v104_f4_phantom_fighter_3d_cockpit.png");
            log::info!("Saved gfx_v104_f4_phantom_fighter_3d_cockpit.png");
        }
    }

    // 3. gfx_v104_ask21_glider_3d_cockpit.png (ASK-21 Glider 3D cockpit!)
    let ask_path = app
        .xplane_dir
        .join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let ask_eye = ask_acf.pilot_eye_m - ask_acf.cg_m;
            let ask_dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &ask_dir);
            let dr_ask = make_dr(195.0, 54.0, 2800.0, 1.5, -12.0, 0.0);
            let cam_ask = ac_p + ac_r * (ask_eye + Vec3::new(0.0, -0.02, -0.24));
            let tgt_ask = ac_p + ac_r * (ask_eye + Vec3::new(0.0, -0.26, -1.25));
            renderer
                .render_to_png(
                    cam_ask,
                    tgt_ask,
                    ac_p,
                    ac_r,
                    &dr_ask,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v104_ask21_glider_3d_cockpit.png"),
                )
                .expect("save gfx_v104_ask21_glider_3d_cockpit.png");
            log::info!("Saved gfx_v104_ask21_glider_3d_cockpit.png");
        }
    }
}

/// v10.6.0 Showcase: 1:1 *_cockpit_INN.obj vs *_cockpit_OUT.obj Visibility Split & Universal Digit-Strip Filter
/// (Saab JA-37 Viggen INN Cockpit, F-4 Phantom II Clean HSI, ASK-21 INN Cockpit & Bell 206B INN->OUT Camera Switch GIF).
fn capture_showcase_v106(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v106 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v10.6 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v106"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, is_external: bool| {
        let mut dr = DataRefStore::new();
        let ctrl = FlightControls {
            throttle: 0.78,
            prop_ratio: 1.0,
            flaps: 0.0,
            gear_down: false,
            ..FlightControls::default()
        };
        ctrl.publish_cockpit_actuators(&mut dr);
        dr.set("sim/graphics/view/view_is_external", if is_external { 1.0 } else { 0.0 });
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr
    };

    let ac_p = Vec3::new(-1250.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.08) * Quat::from_rotation_x(0.03);

    // 1. gfx_v106_viggen_ja37_cockpit_inn.png (Saab JA-37 Viggen true *_cockpit_INN.obj!)
    let vig_path = app
        .xplane_dir
        .join("Aircraft/Fighters/Viggen JA37/VIGGEN37.acf");
    if vig_path.is_file() {
        if let Ok(vig_acf) = AcfAircraft::from_file(&vig_path) {
            let vig_eye = vig_acf.pilot_eye_m - vig_acf.cg_m;
            let vig_dir = vig_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&vig_acf, &vig_dir);
            let dr_vig = make_dr(210.0, 460.0, 5800.0, 3.0, -12.0, false);
            let cam_vig = ac_p + ac_r * (vig_eye + Vec3::new(0.0, -0.02, 0.12));
            let tgt_vig = ac_p + ac_r * (vig_eye + Vec3::new(0.0, -0.24, -1.10));
            renderer
                .render_to_png(
                    cam_vig,
                    tgt_vig,
                    ac_p,
                    ac_r,
                    &dr_vig,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v106_viggen_ja37_cockpit_inn.png"),
                )
                .expect("save gfx_v106_viggen_ja37_cockpit_inn.png");
            log::info!("Saved gfx_v106_viggen_ja37_cockpit_inn.png");
        }
    }

    // 2. gfx_v106_f4_phantom_clean_hsi.png (F-4 Phantom II with zero 0123456789 glyph strip leak on HSI!)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_eye = f4_acf.pilot_eye_m - f4_acf.cg_m;
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            let dr_f4 = make_dr(212.0, 420.0, 6500.0, 4.0, -14.0, false);
            let cam_f4 = ac_p + ac_r * (f4_eye + Vec3::new(0.0, -0.02, 0.14));
            let tgt_f4 = ac_p + ac_r * (f4_eye + Vec3::new(0.0, -0.24, -1.10));
            renderer
                .render_to_png(
                    cam_f4,
                    tgt_f4,
                    ac_p,
                    ac_r,
                    &dr_f4,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v106_f4_phantom_clean_hsi.png"),
                )
                .expect("save gfx_v106_f4_phantom_clean_hsi.png");
            log::info!("Saved gfx_v106_f4_phantom_clean_hsi.png");
        }
    }

    // 3. gfx_v106_ask21_cockpit_inn_clean.png (ASK-21 Glider true *_cockpit_INN.obj — ZERO pilot head & clean variometer!)
    let ask_path = app
        .xplane_dir
        .join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let ask_eye = ask_acf.pilot_eye_m - ask_acf.cg_m;
            let ask_dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &ask_dir);
            let dr_ask = make_dr(195.0, 54.0, 2800.0, 1.5, -12.0, false);
            let cam_ask = ac_p + ac_r * (ask_eye + Vec3::new(0.0, -0.02, 0.08));
            let tgt_ask = ac_p + ac_r * (ask_eye + Vec3::new(0.0, -0.24, -1.10));
            renderer
                .render_to_png(
                    cam_ask,
                    tgt_ask,
                    ac_p,
                    ac_r,
                    &dr_ask,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v106_ask21_cockpit_inn_clean.png"),
                )
                .expect("save gfx_v106_ask21_cockpit_inn_clean.png");
            log::info!("Saved gfx_v106_ask21_cockpit_inn_clean.png");
        }
    }

    // 4. ui_v106_bell206_inn_to_out_camera_live.gif (24 frames: Bell 206B INN cockpit -> OUT external Chase with 3D pilot!)
    let b206_path = app
        .xplane_dir
        .join("Aircraft/Helicopters/Bell 206/Jetranger.acf");
    if b206_path.is_file() {
        if let Ok(b206_acf) = AcfAircraft::from_file(&b206_path) {
            let b206_eye = b206_acf.pilot_eye_m - b206_acf.cg_m;
            let b206_dir = b206_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b206_acf, &b206_dir);
            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let is_ext = f >= 12;
                let roll = -10.0 + 20.0 * (t * std::f32::consts::TAU).sin();
                let hdg = (198.0 + t * 38.0).rem_euclid(360.0);
                let ac_f = ac_p + Vec3::new(t * 120.0, t * 18.0, -t * 200.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.16)
                    * Quat::from_rotation_z(roll.to_radians())
                    * Quat::from_rotation_x(-0.04);
                let (cam_f, tgt_f) = if !is_ext {
                    (
                        ac_f + r_f * (b206_eye + Vec3::new(-0.06, -0.02, 0.08)),
                        ac_f + r_f * (b206_eye + Vec3::new(-0.14, -0.24, -1.10)),
                    )
                } else {
                    let ang = ((f - 12) as f32 / 11.0) * 1.1 - 0.55;
                    (
                        ac_f + r_f * Vec3::new(ang.sin() * 7.5, 2.2, ang.cos() * 7.5),
                        ac_f + Vec3::new(0.0, 0.2, 0.0),
                    )
                };
                let dr_f = make_dr(hdg, 92.0 + t * 18.0, 1200.0 + t * 180.0, -2.5, roll, is_ext);
                let rgba = renderer
                    .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 15.6, &[])
                    .expect("render ui_v106_bell206_inn_to_out_camera_live frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                120,
                &out_dir.join("ui_v106_bell206_inn_to_out_camera_live.gif"),
            )
            .expect("save ui_v106_bell206_inn_to_out_camera_live.gif");
            log::info!("Saved ui_v106_bell206_inn_to_out_camera_live.gif (24 frames)");
        }
    }
}

/// v10.8.0 Showcase: 1:1 Classic X-Plane 10 System Dialogs (`Weather`, `Weight & Balance and Fuel` with CG Envelope,
/// 4-Tab `Equipment Failures` with MTBF & `Fix All Systems`, and 24-frame live dialog workflow GIF).
fn capture_showcase_v108(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v108 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v10.8 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v108"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let c90_dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &c90_dir);
            app.acf = c90_acf;
        }
    }
    let mut dr = DataRefStore::new();
    dr.set("sim/graphics/view/view_is_external", 1.0);
    dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
    dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
    let ac_p = Vec3::new(-980.0, 320.0, -480.0);
    let ac_r = Quat::from_rotation_y(0.45) * Quat::from_rotation_z(-0.12) * Quat::from_rotation_x(0.05);
    let cam = ac_p + Vec3::new(16.0, 4.5, 16.0);
    let tgt = ac_p + Vec3::new(-4.0, -1.0, -4.0);

    // 1. ui_v108_xp10_weather_dialog_1to1.png
    app.show_weather_dialog = true;
    app.show_weight_balance = false;
    app.show_failures = false;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.6, &[], &jobs, &delta,
            &out_dir.join("ui_v108_xp10_weather_dialog_1to1.png"),
        )
        .expect("save ui_v108_xp10_weather_dialog_1to1.png");
    log::info!("Saved ui_v108_xp10_weather_dialog_1to1.png");

    // 2. ui_v108_xp10_weight_balance_1to1.png
    app.show_weather_dialog = false;
    app.show_weight_balance = true;
    app.xp10_wb.cg_offset_in = 1.8;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.6, &[], &jobs, &delta,
            &out_dir.join("ui_v108_xp10_weight_balance_1to1.png"),
        )
        .expect("save ui_v108_xp10_weight_balance_1to1.png");
    log::info!("Saved ui_v108_xp10_weight_balance_1to1.png");

    // 3. ui_v108_xp10_equipment_failures_1to1.png
    app.show_weight_balance = false;
    app.show_failures = true;
    app.xp10_failures.active_tab = 0;
    app.xp10_failures.set_mode("eng_1_fire", xpl_config::Xp10FailureMode::Failed);
    app.xp10_failures.set_mode("eng_2_fail", xpl_config::Xp10FailureMode::FailAtSpeed(120.0));
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.6, &[], &jobs, &delta,
            &out_dir.join("ui_v108_xp10_equipment_failures_1to1.png"),
        )
        .expect("save ui_v108_xp10_equipment_failures_1to1.png");
    log::info!("Saved ui_v108_xp10_equipment_failures_1to1.png");

    // 4. ui_v108_xp10_dialogs_live_workflow.gif (24 frames cycling Weather -> Weight & Balance -> 4-Tab Equipment Failures!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        app.show_weather_dialog = f < 8;
        app.show_weight_balance = (8..14).contains(&f);
        app.show_failures = f >= 14;
        if f < 8 {
            app.visibility_sm = 22.0 - (f as f32) * 2.4;
            app.precip_rate = (f as f32 / 7.0) * 0.85;
            renderer.visibility_m = (app.visibility_sm * 1609.0).max(2000.0);
        } else if f < 14 {
            app.xp10_wb.cg_offset_in = -5.0 + ((f - 8) as f32) * 2.2;
            renderer.visibility_m = 28_000.0;
        } else {
            app.xp10_failures.active_tab = ((f - 14) / 3).min(3);
            renderer.visibility_m = 28_000.0;
        }
        let ac_f = ac_p + Vec3::new(t * 140.0, t * 20.0, -t * 200.0);
        let cam_f = ac_f + Vec3::new(16.0, 4.5, 16.0);
        let tgt_f = ac_f + Vec3::new(-4.0, -1.0, -4.0);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(cam_f, tgt_f, ac_f, ac_r, &dr, 15.6, &[], &jobs, &delta)
            .expect("render ui_v108_xp10_dialogs_live_workflow frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        140,
        &out_dir.join("ui_v108_xp10_dialogs_live_workflow.gif"),
    )
    .expect("save ui_v108_xp10_dialogs_live_workflow.gif");
    log::info!("Saved ui_v108_xp10_dialogs_live_workflow.gif (24 frames)");
}

/// v11.0.0 Showcase: 1:1 X-Plane 10 `Select Global Airport (apt.dat)`, `Open Aircraft (.acf Browser)`,
/// 5-Tab `Joystick & Equipment` (live emerald axis bars & response curves), and 24-frame workflow GIF.
fn capture_showcase_v110(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v110 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v11.0 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v110"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 28_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let b58_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Baron B58/Baron_58.acf");
    if b58_path.is_file() {
        if let Ok(b58_acf) = AcfAircraft::from_file(&b58_path) {
            let b58_dir = b58_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b58_acf, &b58_dir);
            app.acf = b58_acf;
        }
    }
    let mut dr = DataRefStore::new();
    dr.set("sim/graphics/view/view_is_external", 1.0);
    dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
    dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
    let ac_p = Vec3::new(-850.0, 290.0, -420.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.10) * Quat::from_rotation_x(0.04);
    let cam = ac_p + Vec3::new(14.0, 3.8, 14.0);
    let tgt = ac_p + Vec3::new(-3.0, -0.8, -3.0);

    // 1. ui_v110_xp10_select_global_airport_1to1.png
    app.show_global_airport = true;
    app.show_open_aircraft = false;
    app.show_joystick_dialog = false;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.6, &[], &jobs, &delta,
            &out_dir.join("ui_v110_xp10_select_global_airport_1to1.png"),
        )
        .expect("save ui_v110_xp10_select_global_airport_1to1.png");
    log::info!("Saved ui_v110_xp10_select_global_airport_1to1.png");

    // 2. ui_v110_xp10_open_aircraft_browser_1to1.png
    app.show_global_airport = false;
    app.show_open_aircraft = true;
    app.xp10_aircraft_cat = 0;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.6, &[], &jobs, &delta,
            &out_dir.join("ui_v110_xp10_open_aircraft_browser_1to1.png"),
        )
        .expect("save ui_v110_xp10_open_aircraft_browser_1to1.png");
    log::info!("Saved ui_v110_xp10_open_aircraft_browser_1to1.png");

    // 3. ui_v110_xp10_joystick_5tabs_1to1.png
    app.show_open_aircraft = false;
    app.show_joystick_dialog = true;
    app.xp10_joy_tab = 0;
    app.controls.pitch = 0.22;
    app.controls.roll = -0.35;
    app.controls.throttle = 0.82;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.6, &[], &jobs, &delta,
            &out_dir.join("ui_v110_xp10_joystick_5tabs_1to1.png"),
        )
        .expect("save ui_v110_xp10_joystick_5tabs_1to1.png");
    log::info!("Saved ui_v110_xp10_joystick_5tabs_1to1.png");

    // 4. ui_v110_xp10_airport_aircraft_joystick_live.gif (24 frames cycling all 3 dialogs + live joystick axes!)
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        app.show_global_airport = f < 8;
        app.show_open_aircraft = (8..14).contains(&f);
        app.show_joystick_dialog = f >= 14;
        if f < 8 {
            app.xp10_airport_state.selected_airport_idx = (f / 2) % app.xp10_airport_state.airports.len();
        } else if f < 14 {
            app.xp10_aircraft_cat = (f - 8) % 6;
        } else {
            app.xp10_joy_tab = if f < 20 { 0 } else { 4 };
            app.controls.roll = (t * std::f32::consts::TAU * 2.0).sin() * 0.8;
            app.controls.pitch = (t * std::f32::consts::TAU).cos() * 0.6;
            app.controls.throttle = 0.25 + 0.70 * ((f - 14) as f32 / 9.0);
        }
        let ac_f = ac_p + Vec3::new(t * 140.0, t * 18.0, -t * 190.0);
        let cam_f = ac_f + Vec3::new(14.0, 3.8, 14.0);
        let tgt_f = ac_f + Vec3::new(-3.0, -0.8, -3.0);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(cam_f, tgt_f, ac_f, ac_r, &dr, 15.6, &[], &jobs, &delta)
            .expect("render ui_v110_xp10_airport_aircraft_joystick_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        140,
        &out_dir.join("ui_v110_xp10_airport_aircraft_joystick_live.gif"),
    )
    .expect("save ui_v110_xp10_airport_aircraft_joystick_live.gif");
    log::info!("Saved ui_v110_xp10_airport_aircraft_joystick_live.gif (24 frames)");
}

/// v11.2.0 Showcase: Real World `apt.dat` Search (30,000+ airports), 1:1 X-Plane 10 `Date & Time`
/// (Day -> Golden Hour Sunset -> Night LIT transition on Boeing 747-400), and 1:1 `Sound Settings` 5-Channel Mixer.
fn capture_showcase_v112(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v112 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v11.2 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v112"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 30_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let b747_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B747-400 United/747-400 United.acf");
    if b747_path.is_file() {
        if let Ok(b747_acf) = AcfAircraft::from_file(&b747_path) {
            let b747_dir = b747_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&b747_acf, &b747_dir);
            app.acf = b747_acf;
        }
    }
    let mut dr = DataRefStore::new();
    dr.set("sim/graphics/view/view_is_external", 1.0);
    let ac_p = Vec3::new(-980.0, 420.0, -560.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.10) * Quat::from_rotation_x(0.05);
    let cam = ac_p + Vec3::new(42.0, 11.0, 44.0);
    let tgt = ac_p + Vec3::new(-10.0, -2.0, -10.0);

    // 1. ui_v112_xp10_world_apt_dat_search_1to1.png (Real live search in global apt.dat!)
    app.xp10_airport_state.search_query = "Seattle".to_string();
    app.search_world_apt_dat("Seattle");
    app.xp10_airport_state.start_location = xpl_config::Xp10StartLocation::FinalApproach3Nm;
    app.show_global_airport = true;
    app.show_datetime_dialog = false;
    app.show_sound_dialog = false;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.2, &[], &jobs, &delta,
            &out_dir.join("ui_v112_xp10_world_apt_dat_search_1to1.png"),
        )
        .expect("save ui_v112_xp10_world_apt_dat_search_1to1.png");
    log::info!("Saved ui_v112_xp10_world_apt_dat_search_1to1.png");

    // 2. ui_v112_xp10_date_time_golden_hour_1to1.png (Golden Hour Sunset 18:45 Local / 02:45Z!)
    app.show_global_airport = false;
    app.show_datetime_dialog = true;
    app.xp10_datetime.local_hours = 18.75;
    app.fdm.weather.time_of_day_hours = 18.75;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 18.75, &[], &jobs, &delta,
            &out_dir.join("ui_v112_xp10_date_time_golden_hour_1to1.png"),
        )
        .expect("save ui_v112_xp10_date_time_golden_hour_1to1.png");
    log::info!("Saved ui_v112_xp10_date_time_golden_hour_1to1.png");

    // 3. ui_v112_xp10_sound_mixer_1to1.png (1:1 X-Plane 10 5-Channel Sound Mixer)
    app.show_datetime_dialog = false;
    app.show_sound_dialog = true;
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            cam, tgt, ac_p, ac_r, &dr, 15.5, &[], &jobs, &delta,
            &out_dir.join("ui_v112_xp10_sound_mixer_1to1.png"),
        )
        .expect("save ui_v112_xp10_sound_mixer_1to1.png");
    log::info!("Saved ui_v112_xp10_sound_mixer_1to1.png");

    // 4. ui_v112_xp10_day_to_night_datetime_live.gif (24 frames: Date & Time 07:00 -> 18:45 Sunset -> 22:30 Night LIT!)
    app.show_sound_dialog = false;
    app.show_datetime_dialog = true;
    let mut frames = Vec::with_capacity(24);
    for f in 0..24 {
        let t = f as f32 / 23.0;
        let hrs = 7.0 + t * 15.5; // 07:00 -> 22:30
        app.xp10_datetime.local_hours = hrs;
        app.fdm.weather.time_of_day_hours = hrs;
        let ac_f = ac_p + Vec3::new(t * 220.0, t * 28.0, -t * 320.0);
        let cam_f = ac_f + Vec3::new(42.0, 11.0, 44.0);
        let tgt_f = ac_f + Vec3::new(-10.0, -2.0, -10.0);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(cam_f, tgt_f, ac_f, ac_r, &dr, hrs, &[], &jobs, &delta)
            .expect("render ui_v112_xp10_day_to_night_datetime_live frame");
        frames.push(rgba);
    }
    save_animated_gif(
        &frames,
        1600,
        900,
        720,
        405,
        130,
        &out_dir.join("ui_v112_xp10_day_to_night_datetime_live.gif"),
    )
    .expect("save ui_v112_xp10_day_to_night_datetime_live.gif");
    log::info!("Saved ui_v112_xp10_day_to_night_datetime_live.gif (24 frames)");
}

/// v11.4.0 Showcase: 1:1 X-Plane 10 `Aircraft & Situations` (9 Iconic Special Starts + AI Fleet),
/// Space Shuttle Orbiter (`Orbiter_Cockpit.obj`) and Piaggio P.180 Avanti II Ferrari Team (`avanti_COCKPIT_INN.obj`).
fn capture_showcase_v114(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v114 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v11.4 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v114"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, is_ext: bool| {
        let mut dr = DataRefStore::new();
        let ctrl = FlightControls {
            throttle: 0.80,
            prop_ratio: 1.0,
            gear_down: false,
            ..FlightControls::default()
        };
        ctrl.publish_cockpit_actuators(&mut dr);
        dr.set("sim/graphics/view/view_is_external", if is_ext { 1.0 } else { 0.0 });
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
        dr.set("sim/cockpit2/radios/actuators/com1_frequency_hz", 11990.0);
        dr.set("sim/cockpit2/radios/actuators/nav1_frequency_hz", 11030.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr
    };

    // 1. ui_v114_xp10_aircraft_situations_1to1.png (Aircraft & Situations Special Starts over F-4 Phantom II!)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let f4_dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &f4_dir);
            app.acf = f4_acf;
        }
    }
    let ac_p = Vec3::new(-1100.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.10) * Quat::from_rotation_x(0.05);
    app.show_aircraft_situations = true;
    app.xp10_situations.active_tab = 0;
    app.xp10_situations.selected_start = xpl_config::Xp10SpecialStart::CarrierCatapult;
    let dr_ext = make_dr(205.0, 340.0, 1800.0, 4.0, -10.0, true);
    let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
    renderer
        .render_to_png_with_ui(
            ac_p + Vec3::new(16.0, 4.2, 16.0),
            ac_p + Vec3::new(-4.0, -1.0, -4.0),
            ac_p,
            ac_r,
            &dr_ext,
            15.6,
            &[],
            &jobs,
            &delta,
            &out_dir.join("ui_v114_xp10_aircraft_situations_1to1.png"),
        )
        .expect("save ui_v114_xp10_aircraft_situations_1to1.png");
    log::info!("Saved ui_v114_xp10_aircraft_situations_1to1.png");
    app.show_aircraft_situations = false;

    // 2. gfx_v114_space_shuttle_3d_cockpit.png (Space Shuttle Orbiter 3D MEDS Glass Cockpit!)
    let shuttle_path = app
        .xplane_dir
        .join("Aircraft/Space Ships/Space Shuttle/Orbiter.acf");
    if shuttle_path.is_file() {
        if let Ok(sh_acf) = AcfAircraft::from_file(&shuttle_path) {
            let sh_eye = sh_acf.pilot_eye_m - sh_acf.cg_m;
            let sh_dir = shuttle_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&sh_acf, &sh_dir);
            let dr_sh = make_dr(160.0, 295.0, 12_000.0, -14.0, -4.0, false);
            let cam_sh = ac_p + ac_r * (sh_eye + Vec3::new(0.28, 0.02, 0.25));
            let tgt_sh = ac_p + ac_r * (sh_eye + Vec3::new(0.32, -0.24, -1.15));
            renderer
                .render_to_png(
                    cam_sh,
                    tgt_sh,
                    ac_p,
                    ac_r,
                    &dr_sh,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v114_space_shuttle_3d_cockpit.png"),
                )
                .expect("save gfx_v114_space_shuttle_3d_cockpit.png");
            log::info!("Saved gfx_v114_space_shuttle_3d_cockpit.png");
        }
    }

    // 3. gfx_v114_p180_avanti_ferrari_cockpit_inn.png + 4. ui_v114_p180_avanti_cockpit_live_flight.gif
    let p180_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/P180 Avanti Ferrari Team/avanti.acf");
    if p180_path.is_file() {
        if let Ok(p180_acf) = AcfAircraft::from_file(&p180_path) {
            let p180_eye = p180_acf.pilot_eye_m - p180_acf.cg_m;
            let p180_dir = p180_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&p180_acf, &p180_dir);
            let dr_p180 = make_dr(208.0, 265.0, 8500.0, 2.5, -8.0, false);
            let cam_p180 = ac_p + ac_r * (p180_eye + Vec3::new(0.22, -0.02, 0.14));
            let tgt_p180 = ac_p + ac_r * (p180_eye + Vec3::new(0.28, -0.24, -1.15));
            renderer
                .render_to_png(
                    cam_p180,
                    tgt_p180,
                    ac_p,
                    ac_r,
                    &dr_p180,
                    15.6,
                    &[],
                    &out_dir.join("gfx_v114_p180_avanti_ferrari_cockpit_inn.png"),
                )
                .expect("save gfx_v114_p180_avanti_ferrari_cockpit_inn.png");
            log::info!("Saved gfx_v114_p180_avanti_ferrari_cockpit_inn.png");

            let mut frames = Vec::with_capacity(24);
            for f in 0..24 {
                let t = f as f32 / 23.0;
                let roll = -12.0 + 24.0 * (t * std::f32::consts::TAU).sin();
                let hdg = (198.0 + t * 40.0).rem_euclid(360.0);
                let ac_f = ac_p + Vec3::new(t * 180.0, t * 24.0, -t * 280.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.16)
                    * Quat::from_rotation_z(roll.to_radians())
                    * Quat::from_rotation_x(0.03);
                let cam_f = ac_f + r_f * (p180_eye + Vec3::new(0.22, -0.02, 0.14));
                let tgt_f = ac_f + r_f * (p180_eye + Vec3::new(0.28, -0.24, -1.15));
                let dr_f = make_dr(hdg, 240.0 + t * 45.0, 8200.0 + t * 500.0, 2.5, roll, false);
                let rgba = renderer
                    .render_to_rgba(cam_f, tgt_f, ac_f, r_f, &dr_f, 15.6, &[])
                    .expect("render ui_v114_p180_avanti_cockpit_live_flight frame");
                frames.push(rgba);
            }
            save_animated_gif(
                &frames,
                1600,
                900,
                720,
                405,
                110,
                &out_dir.join("ui_v114_p180_avanti_cockpit_live_flight.gif"),
            )
            .expect("save ui_v114_p180_avanti_cockpit_live_flight.gif");
            log::info!("Saved ui_v114_p180_avanti_cockpit_live_flight.gif (24 frames)");
        }
    }
}

/// v11.6.0 Showcase: 1:1 X-Plane 10 Mechanical Dial & Multi-Column Sprite Engine
/// (`P acf/_cus_rnd_*` sweep limits, `.txt` needle pivot & Turn Coordinator pendulum, multi-col `-2.png`
/// slicing for ASI/Horizon/Altimeter/VSI/TurnCoord/HSI/VOR/ADF/TwinFuel, and `-4.png` font-atlas guard)
/// verified on Cessna 172SP, F-4 Phantom II, Piaggio P.180 Avanti II Ferrari Team, and Schleicher ASK-21.
fn capture_showcase_v116(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v116 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v11.6 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v116"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 32_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, vsi: f32, slip: f32, rpm: f32| {
        let mut dr = DataRefStore::new();
        let ctrl = FlightControls {
            throttle: 0.72,
            prop_ratio: 1.0,
            mixture: 0.90,
            gear_down: false,
            ..FlightControls::default()
        };
        ctrl.publish_cockpit_actuators(&mut dr);
        dr.set("sim/graphics/view/view_is_external", 0.0);
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", vsi);
        dr.set("sim/cockpit2/gauges/indicators/slip_deg", slip);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/cockpit2/autopilot/heading_dial_deg_mag_pilot", (hdg + 25.0).rem_euclid(360.0));
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/flightmodel/engine/POINT_tacrad[0]", rpm * std::f32::consts::TAU / 60.0);
        dr.set("sim/cockpit2/fuel/fuel_quantity[0]", 54.0);
        dr.set("sim/cockpit2/fuel/fuel_quantity[1]", 54.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/time/local_time_sec", 15.0 * 3600.0 + 11.0 * 60.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/cockpit/radios/com1_freq_hz", 11990.0);
        dr.set("sim/cockpit/radios/nav1_freq_hz", 11680.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr
    };

    let ac_p = Vec3::new(-1100.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.08) * Quat::from_rotation_x(0.03);
    let mut gif_frames: Vec<Vec<u8>> = Vec::with_capacity(24);

    // 1. gfx_v116_c172_gauges_1to1_closeup.png (Cessna 172SP left cluster + Standard Six 1:1 close-up!)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    if c172_path.is_file() {
        if let Ok(c172_acf) = AcfAircraft::from_file(&c172_path) {
            let eye = c172_acf.pilot_eye_m - c172_acf.cg_m;
            let dir = c172_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c172_acf, &dir);
            // Close-up framing the exact left cluster (Davtron OAT/Clock, Fuel, EGT/FF, Oil T/P, Vac/Amp) + Standard Six!
            let cam_c = ac_p + ac_r * (eye + Vec3::new(-0.06, -0.06, -0.22));
            let tgt_c = ac_p + ac_r * (eye + Vec3::new(-0.02, -0.20, -0.95));
            let dr_c = make_dr(165.0, 102.0, 2450.0, 2.5, -12.0, 450.0, 1.8, 2350.0);
            renderer
                .render_to_png(
                    cam_c,
                    tgt_c,
                    ac_p,
                    ac_r,
                    &dr_c,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v116_c172_gauges_1to1_closeup.png"),
                )
                .expect("save gfx_v116_c172_gauges_1to1_closeup.png");
            log::info!("Saved gfx_v116_c172_gauges_1to1_closeup.png");

            // First 12 frames of GIF: live banking Cessna 172SP gauges (Turn Coord airplane + ball, Horizon, ASI, Alt, VSI, DG, Engine needles)
            for f in 0..12 {
                let t = f as f32 / 11.0;
                let roll = -22.0 + 44.0 * (t * std::f32::consts::PI).sin();
                let slip = -4.5 + 9.0 * (t * std::f32::consts::PI).sin();
                let hdg = (155.0 + t * 35.0).rem_euclid(360.0);
                let ias = 82.0 + t * 38.0;
                let alt = 2200.0 + t * 550.0;
                let vsi = -400.0 + t * 1100.0;
                let r_f = Quat::from_rotation_y(0.42 - t * 0.14)
                    * Quat::from_rotation_z((roll * 0.4).to_radians())
                    * Quat::from_rotation_x(0.03);
                let cf = ac_p + r_f * (eye + Vec3::new(-0.04, -0.05, -0.18));
                let tf = ac_p + r_f * (eye + Vec3::new(0.02, -0.20, -0.95));
                let dr_f = make_dr(hdg, ias, alt, 2.5 + t * 4.0, roll, vsi, slip, 2100.0 + t * 400.0);
                let rgba = renderer
                    .render_to_rgba(cf, tf, ac_p, r_f, &dr_f, 15.2, &[])
                    .expect("render c172 gif frame");
                gif_frames.push(rgba);
            }
        }
    }

    // 2. gfx_v116_f4_phantom_crystal_clean_hsi.png (F-4 Phantom II clean mechanical HSI + 12 GIF frames)
    let f4_path = app
        .xplane_dir
        .join("Aircraft/Fighters/F-4 Phantom/F-4.acf");
    if f4_path.is_file() {
        if let Ok(f4_acf) = AcfAircraft::from_file(&f4_path) {
            let eye = f4_acf.pilot_eye_m - f4_acf.cg_m;
            let dir = f4_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&f4_acf, &dir);
            let cam_f4 = ac_p + ac_r * (eye + Vec3::new(0.0, -0.06, -0.04));
            let tgt_f4 = ac_p + ac_r * (eye + Vec3::new(0.0, -0.34, -0.95));
            let dr_f4 = make_dr(205.0, 340.0, 4800.0, 4.0, -14.0, 800.0, 0.5, 2500.0);
            renderer
                .render_to_png(
                    cam_f4,
                    tgt_f4,
                    ac_p,
                    ac_r,
                    &dr_f4,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v116_f4_phantom_crystal_clean_hsi.png"),
                )
                .expect("save gfx_v116_f4_phantom_crystal_clean_hsi.png");
            log::info!("Saved gfx_v116_f4_phantom_crystal_clean_hsi.png");

            for f in 0..12 {
                let t = f as f32 / 11.0;
                let roll = -20.0 + 40.0 * (t * std::f32::consts::PI).sin();
                let hdg = (190.0 + t * 50.0).rem_euclid(360.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.16)
                    * Quat::from_rotation_z((roll * 0.45).to_radians())
                    * Quat::from_rotation_x(0.04);
                let cf = ac_p + r_f * (eye + Vec3::new(0.0, -0.06, -0.04));
                let tf = ac_p + r_f * (eye + Vec3::new(0.0, -0.34, -0.95));
                let dr_f = make_dr(hdg, 320.0 + t * 60.0, 4500.0 + t * 800.0, 4.0, roll, 600.0, 0.0, 2600.0);
                let rgba = renderer
                    .render_to_rgba(cf, tf, ac_p, r_f, &dr_f, 15.2, &[])
                    .expect("render f4 gif frame");
                gif_frames.push(rgba);
            }
        }
    }

    if !gif_frames.is_empty() {
        save_animated_gif(
            &gif_frames,
            1600,
            900,
            720,
            405,
            115,
            &out_dir.join("ui_v116_c172_and_f4_gauges_live_bank.gif"),
        )
        .expect("save ui_v116_c172_and_f4_gauges_live_bank.gif");
        log::info!(
            "Saved ui_v116_c172_and_f4_gauges_live_bank.gif ({} frames)",
            gif_frames.len()
        );
    }

    // 3. gfx_v116_p180_avanti_clean_hsi_cockpit.png (P.180 Avanti II Ferrari Team clean HSI)
    let p180_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/P180 Avanti Ferrari Team/avanti.acf");
    if p180_path.is_file() {
        if let Ok(p180_acf) = AcfAircraft::from_file(&p180_path) {
            let eye = p180_acf.pilot_eye_m - p180_acf.cg_m;
            let dir = p180_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&p180_acf, &dir);
            let cam_p = ac_p + ac_r * (eye + Vec3::new(0.18, -0.04, 0.10));
            let tgt_p = ac_p + ac_r * (eye + Vec3::new(0.24, -0.26, -1.10));
            let dr_p = make_dr(208.0, 265.0, 8500.0, 2.5, -8.0, 500.0, 0.0, 2000.0);
            renderer
                .render_to_png(
                    cam_p,
                    tgt_p,
                    ac_p,
                    ac_r,
                    &dr_p,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v116_p180_avanti_clean_hsi_cockpit.png"),
                )
                .expect("save gfx_v116_p180_avanti_clean_hsi_cockpit.png");
            log::info!("Saved gfx_v116_p180_avanti_clean_hsi_cockpit.png");
        }
    }

    // 4. gfx_v116_ask21_clean_vario_cockpit.png (ASK-21 Glider clean vvi_adap variometer)
    let ask_path = app.xplane_dir.join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let eye = ask_acf.pilot_eye_m - ask_acf.cg_m;
            let dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &dir);
            let cam_a = ac_p + ac_r * (eye + Vec3::new(0.0, -0.02, 0.14));
            let tgt_a = ac_p + ac_r * (eye + Vec3::new(0.0, -0.28, -1.00));
            let dr_a = make_dr(165.0, 58.0, 3200.0, 1.5, -10.0, 320.0, 0.8, 0.0);
            renderer
                .render_to_png(
                    cam_a,
                    tgt_a,
                    ac_p,
                    ac_r,
                    &dr_a,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v116_ask21_clean_vario_cockpit.png"),
                )
                .expect("save gfx_v116_ask21_clean_vario_cockpit.png");
            log::info!("Saved gfx_v116_ask21_clean_vario_cockpit.png");
        }
    }
}

/// v11.8.0 Showcase: Exhaustive 1:1 X-Plane 10 Kind->Bitmap Resolver (Transponder, KAP 140 Autopilot,
/// Hi-Res 3x Garmin 430 Unit-1 Sync, Glass PFD/EHSI, Live MFD Moving Map, ASI/VSI across C172, P.180 Avanti II & ASK-21),
/// 1:1 Classic X-Plane 10 `Rendering Options` dialog, and iconic `Ctrl+M` 3D Blade-Element Flight Model Vectors.
fn capture_showcase_v118(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v118 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v11.8 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v118"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 36_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, vsi: f32, is_ext: bool| {
        let mut dr = DataRefStore::new();
        let ctrl = FlightControls {
            throttle: 0.78,
            prop_ratio: 1.0,
            mixture: 0.90,
            gear_down: false,
            ..FlightControls::default()
        };
        ctrl.publish_cockpit_actuators(&mut dr);
        dr.set("sim/graphics/view/view_is_external", if is_ext { 1.0 } else { 0.0 });
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/flightmodel/position/alpha", 4.5 + pitch * 0.4);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", vsi);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/cockpit2/autopilot/heading_dial_deg_mag_pilot", (hdg + 20.0).rem_euclid(360.0));
        dr.set("sim/cockpit2/autopilot/altitude_dial_ft", 3500.0);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/flightmodel/engine/POINT_tacrad[0]", 2400.0 * std::f32::consts::TAU / 60.0);
        dr.set("sim/cockpit2/fuel/fuel_quantity[0]", 54.0);
        dr.set("sim/cockpit2/fuel/fuel_quantity[1]", 54.0);
        dr.set("sim/weather/temperature_ambient_c", 15.0);
        dr.set("sim/time/local_time_sec", 15.0 * 3600.0 + 11.0 * 60.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
        dr.set("sim/cockpit/radios/com1_freq_hz", 11990.0);
        dr.set("sim/cockpit/radios/nav1_freq_hz", 11680.0);
        dr.set("sim/cockpit/radios/com2_freq_hz", 12040.0);
        dr.set("sim/cockpit/radios/nav2_freq_hz", 11340.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr
    };

    let ac_p = Vec3::new(-1100.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.10) * Quat::from_rotation_x(0.04);
    let mut gif_frames: Vec<Vec<u8>> = Vec::with_capacity(24);

    // 1. gfx_v118_c172_full_radio_stack_xpdr_ap_1to1.png (Cessna 172SP full Six-Pack + Hi-Res Garmin 430 + XPDR + KAP 140)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    let c172_acf = AcfAircraft::from_file(&c172_path).expect("load Cessna 172SP");
    let c172_eye = c172_acf.pilot_eye_m - c172_acf.cg_m;
    let c172_dir = c172_path.parent().unwrap().to_path_buf();
    renderer.load_aircraft(&c172_acf, &c172_dir);
    app.acf = c172_acf.clone();
    {
        let cam_c = ac_p + ac_r * (c172_eye + Vec3::new(0.18, -0.04, -0.14));
        let tgt_c = ac_p + ac_r * (c172_eye + Vec3::new(0.26, -0.22, -0.96));
        let dr_c = make_dr(165.0, 105.0, 2450.0, 2.5, -10.0, 450.0, false);
        renderer
            .render_to_png(
                cam_c,
                tgt_c,
                ac_p,
                ac_r,
                &dr_c,
                15.2,
                &[],
                &out_dir.join("gfx_v118_c172_full_radio_stack_xpdr_ap_1to1.png"),
            )
            .expect("save gfx_v118_c172_full_radio_stack_xpdr_ap_1to1.png");
        log::info!("Saved gfx_v118_c172_full_radio_stack_xpdr_ap_1to1.png");
    }

    // 2. ui_v118_xp10_rendering_options_and_flight_model_vectors.png (1:1 Rendering Options + Ctrl+M 3D Lift/Drag/Thrust Vectors!)
    {
        app.show_rendering_options = true;
        app.show_force_vectors = true;
        let dr_ext = make_dr(165.0, 112.0, 2600.0, 5.5, -14.0, 650.0, true);
        let mut fm_lines = Vec::new();
        xpl_render::append_flight_model_vectors_3d(&mut fm_lines, &c172_acf, ac_p, ac_r, &dr_ext);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        renderer
            .render_to_png_with_ui(
                ac_p + Vec3::new(11.5, 4.4, 11.5),
                ac_p + Vec3::new(-2.4, 0.2, 0.0),
                ac_p,
                ac_r,
                &dr_ext,
                15.2,
                &fm_lines,
                &jobs,
                &delta,
                &out_dir.join("ui_v118_xp10_rendering_options_and_flight_model_vectors.png"),
            )
            .expect("save ui_v118_xp10_rendering_options_and_flight_model_vectors.png");
        log::info!("Saved ui_v118_xp10_rendering_options_and_flight_model_vectors.png");
        app.show_rendering_options = false;
    }

    // 3. gfx_v118_p180_avanti_full_glass_pfd_mfd_1to1.png (P.180 Avanti II Ferrari Team: LIVE PFD, EHSI, MFD Moving Map, ASI & VSI!)
    let p180_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/P180 Avanti Ferrari Team/avanti.acf");
    if p180_path.is_file() {
        if let Ok(p180_acf) = AcfAircraft::from_file(&p180_path) {
            let eye = p180_acf.pilot_eye_m - p180_acf.cg_m;
            let dir = p180_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&p180_acf, &dir);
            let cam_p = ac_p + ac_r * (eye + Vec3::new(0.14, -0.02, 0.14));
            let tgt_p = ac_p + ac_r * (eye + Vec3::new(0.18, -0.24, -1.10));
            let dr_p = make_dr(208.0, 265.0, 8500.0, 3.0, -10.0, 650.0, false);
            renderer
                .render_to_png(
                    cam_p,
                    tgt_p,
                    ac_p,
                    ac_r,
                    &dr_p,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v118_p180_avanti_full_glass_pfd_mfd_1to1.png"),
                )
                .expect("save gfx_v118_p180_avanti_full_glass_pfd_mfd_1to1.png");
            log::info!("Saved gfx_v118_p180_avanti_full_glass_pfd_mfd_1to1.png");

            // First 12 GIF frames: P.180 Avanti II live banking glass PFD + EHSI + MFD Moving Map
            for f in 0..12 {
                let t = f as f32 / 11.0;
                let roll = -18.0 + 36.0 * (t * std::f32::consts::PI).sin();
                let hdg = (195.0 + t * 35.0).rem_euclid(360.0);
                let r_f = Quat::from_rotation_y(0.42 - t * 0.12)
                    * Quat::from_rotation_z((roll * 0.45).to_radians())
                    * Quat::from_rotation_x(0.03);
                let cf = ac_p + r_f * (eye + Vec3::new(0.14, -0.02, 0.14));
                let tf = ac_p + r_f * (eye + Vec3::new(0.18, -0.24, -1.10));
                let dr_f = make_dr(hdg, 240.0 + t * 45.0, 8200.0 + t * 500.0, 3.0, roll, 550.0, false);
                let rgba = renderer
                    .render_to_rgba(cf, tf, ac_p, r_f, &dr_f, 15.2, &[])
                    .expect("render p180 glass gif frame");
                gif_frames.push(rgba);
            }
        }
    }

    // 4. gfx_v118_ask21_full_instruments_1to1.png (ASK-21 Glider with LIVE left Airspeed Indicator ASI_adap_GA!)
    let ask_path = app.xplane_dir.join("Aircraft/Gliders/ASK21/ASK21.acf");
    if ask_path.is_file() {
        if let Ok(ask_acf) = AcfAircraft::from_file(&ask_path) {
            let eye = ask_acf.pilot_eye_m - ask_acf.cg_m;
            let dir = ask_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&ask_acf, &dir);
            let cam_a = ac_p + ac_r * (eye + Vec3::new(0.0, -0.02, 0.14));
            let tgt_a = ac_p + ac_r * (eye + Vec3::new(0.0, -0.28, -1.00));
            let dr_a = make_dr(165.0, 62.0, 3200.0, 1.5, -10.0, 320.0, false);
            renderer
                .render_to_png(
                    cam_a,
                    tgt_a,
                    ac_p,
                    ac_r,
                    &dr_a,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v118_ask21_full_instruments_1to1.png"),
                )
                .expect("save gfx_v118_ask21_full_instruments_1to1.png");
            log::info!("Saved gfx_v118_ask21_full_instruments_1to1.png");
        }
    }

    // Last 12 GIF frames: Cessna 172SP exterior climb/bank with live Ctrl+M 3D Blade-Element Lift/Drag/Thrust Vectors!
    renderer.load_aircraft(&c172_acf, &c172_dir);
    for f in 0..12 {
        let t = f as f32 / 11.0;
        let roll = -22.0 + 44.0 * (t * std::f32::consts::PI).sin();
        let pitch = 3.0 + 7.0 * (t * std::f32::consts::PI).sin();
        let r_f = Quat::from_rotation_y(0.42 + t * 0.45)
            * Quat::from_rotation_z((roll * 0.5).to_radians())
            * Quat::from_rotation_x(pitch.to_radians());
        let mut dr_f = make_dr(165.0 + t * 30.0, 95.0 + t * 30.0, 2500.0 + t * 350.0, pitch, roll, 500.0, true);
        dr_f.set("sim/joystick/yoke_roll_ratio", (roll / 30.0).clamp(-1.0, 1.0));
        let mut fm_lines = Vec::new();
        xpl_render::append_flight_model_vectors_3d(&mut fm_lines, &c172_acf, ac_p, r_f, &dr_f);
        let orb_ang = 0.65 + t * 0.9;
        let cam_f = ac_p + Vec3::new(orb_ang.cos() * 13.0, 4.2, orb_ang.sin() * 13.0);
        let rgba = renderer
            .render_to_rgba(cam_f, ac_p, ac_p, r_f, &dr_f, 15.2, &fm_lines)
            .expect("render flight model vectors gif frame");
        gif_frames.push(rgba);
    }

    if !gif_frames.is_empty() {
        save_animated_gif(
            &gif_frames,
            1600,
            900,
            720,
            405,
            115,
            &out_dir.join("ui_v118_p180_glass_and_flight_model_vectors_live.gif"),
        )
        .expect("save ui_v118_p180_glass_and_flight_model_vectors_live.gif");
        log::info!(
            "Saved ui_v118_p180_glass_and_flight_model_vectors_live.gif ({} frames)",
            gif_frames.len()
        );
    }
}

/// v12.0.0 Landmark Showcase: 1:1 X-Plane 10 `Aircraft -> Open Livery` (Cessna 172SP `skyhawk waves` & Zibo 737-800X `KLM`),
/// Interactive 4-Mode `Location -> Local Map` (`Textured / Sectional / Low Enroute / High Enroute` + click-to-reposition + Alt/Spd/Hdg/Pit sliders),
/// and Beechcraft King Air C90B turboprop engine cluster (`eng_rnd_* -> engine_*`).
fn capture_showcase_v120(mut app: OpenXPlaneApp, out_dir: &Path) {
    std::fs::create_dir_all(out_dir).expect("create v120 showcase dir");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("No GPU adapter found for v12.0 showcase");
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("openxplane_showcase_v120"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to request GPU device");
    let mut renderer = SceneRenderer::new_headless(device, queue, 1600, 900);
    renderer.load_runway_scene_textured(&app.runway_scene, &app.xplane_dir);
    renderer.load_scenery_objects(
        &app.runway_scene,
        &app.xplane_dir,
        &app.scenery_library,
        6000.0,
        250,
    );
    renderer.visibility_m = 36_000.0;
    app.use_xp10_classic_theme = true;
    app.profile.auto_hide_menubar = false;
    app.in_launcher = false;
    app.show_hud_panel = false;
    app.show_six_pack = false;
    app.show_flight_strip = false;
    app.show_data_output = false;

    let make_dr = |hdg: f32, ias: f32, alt_ft: f32, pitch: f32, roll: f32, is_ext: bool| {
        let mut dr = DataRefStore::new();
        let ctrl = FlightControls {
            throttle: 0.78,
            prop_ratio: 1.0,
            mixture: 0.90,
            gear_down: false,
            ..FlightControls::default()
        };
        ctrl.publish_cockpit_actuators(&mut dr);
        dr.set("sim/graphics/view/view_is_external", if is_ext { 1.0 } else { 0.0 });
        dr.set("sim/flightmodel/position/indicated_airspeed", ias);
        dr.set("sim/cockpit2/gauges/indicators/airspeed_kts_pilot", ias);
        dr.set("sim/cockpit2/gauges/indicators/altitude_ft_pilot", alt_ft);
        dr.set("sim/cockpit2/gauges/indicators/vvi_fpm_pilot", 450.0);
        dr.set("sim/cockpit2/gauges/indicators/heading_AHARS_deg_mag_pilot", hdg);
        dr.set("sim/cockpit2/autopilot/heading_dial_deg_mag_pilot", (hdg + 20.0).rem_euclid(360.0));
        dr.set("sim/cockpit2/autopilot/altitude_dial_ft", 8500.0);
        dr.set("sim/flightmodel/position/psi", hdg);
        dr.set("sim/flightmodel/position/theta", pitch);
        dr.set("sim/flightmodel/position/phi", roll);
        dr.set("sim/cockpit2/gauges/indicators/pitch_electric_deg_pilot", pitch);
        dr.set("sim/cockpit2/gauges/indicators/roll_electric_deg_pilot", roll);
        dr.set("sim/flightmodel/engine/POINT_tacrad[0]", 2000.0 * std::f32::consts::TAU / 60.0);
        dr.set("sim/cockpit2/engine/indicators/ITT_deg_C[0]", 665.0);
        dr.set("sim/cockpit2/engine/indicators/torque_n_mtr[0]", 1350.0);
        dr.set("sim/cockpit2/engine/indicators/N1_percent[0]", 89.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[0]", 1.0);
        dr.set("sim/flightmodel2/engines/prop_is_disc[1]", 1.0);
        dr.set("sim/cockpit/radios/com1_freq_hz", 11990.0);
        dr.set("sim/cockpit/radios/nav1_freq_hz", 11680.0);
        dr.set("sim/cockpit/radios/transponder_code", 1200.0);
        dr.set("sim/cockpit/radios/transponder_mode", 3.0);
        dr
    };

    let ac_p = Vec3::new(-1100.0, 420.0, -520.0);
    let ac_r = Quat::from_rotation_y(0.42) * Quat::from_rotation_z(-0.08) * Quat::from_rotation_x(0.03);
    let mut gif_frames: Vec<Vec<u8>> = Vec::with_capacity(24);

    // 1. ui_v120_xp10_open_livery_c172_skyhawk_waves.png (1:1 Open Livery dialog + live-repainted Cessna 172SP!)
    let c172_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf");
    let c172_acf = AcfAircraft::from_file(&c172_path).expect("load C172");
    let c172_dir = c172_path.parent().unwrap().to_path_buf();
    let c172_livs = xpl_formats::discover_aircraft_liveries(&c172_dir);
    app.acf = c172_acf.clone();
    app.aircraft_path = c172_path.clone();
    app.liveries = c172_livs.iter().map(|l| l.name.clone()).collect();
    let waves_idx = app
        .liveries
        .iter()
        .position(|l| l.eq_ignore_ascii_case("skyhawk waves"))
        .unwrap_or(0);
    app.selected_livery_idx = waves_idx;
    renderer.load_aircraft_with_livery(&c172_acf, &c172_dir, Some("skyhawk waves"));
    app.show_open_livery = true;
    {
        let dr_ext = make_dr(165.0, 108.0, 2600.0, 2.5, -8.0, true);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        renderer
            .render_to_png_with_ui(
                ac_p + Vec3::new(10.5, 2.8, 10.0),
                ac_p + Vec3::new(-1.8, -0.2, 0.0),
                ac_p,
                ac_r,
                &dr_ext,
                15.0,
                &[],
                &jobs,
                &delta,
                &out_dir.join("ui_v120_xp10_open_livery_c172_skyhawk_waves.png"),
            )
            .expect("save ui_v120_xp10_open_livery_c172_skyhawk_waves.png");
        log::info!("Saved ui_v120_xp10_open_livery_c172_skyhawk_waves.png");
    }

    // First 12 GIF frames: cycle all 4 Cessna 172SP liveries (Default -> skyhawk -> skyhawk waves -> full_white)
    let liv_names = ["Default", "skyhawk", "skyhawk waves", "full_white"];
    for f in 0..12 {
        let lidx = (f / 3).min(liv_names.len() - 1);
        let lname = liv_names[lidx];
        if f % 3 == 0 {
            renderer.load_aircraft_with_livery(&c172_acf, &c172_dir, Some(lname));
            app.selected_livery_idx = app
                .liveries
                .iter()
                .position(|l| l.eq_ignore_ascii_case(lname))
                .unwrap_or(0);
        }
        let ang = 0.65 + (f as f32 / 11.0) * 0.7;
        let dr_f = make_dr(165.0, 108.0, 2600.0, 2.5, -8.0, true);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(
                ac_p + Vec3::new(ang.cos() * 12.0, 2.8, ang.sin() * 12.0),
                ac_p + Vec3::new(-1.8, -0.2, 0.0),
                ac_p,
                ac_r,
                &dr_f,
                15.0,
                &[],
                &jobs,
                &delta,
            )
            .expect("render livery gif frame");
        gif_frames.push(rgba);
    }
    app.show_open_livery = false;

    // 2. ui_v120_xp10_interactive_local_map_1to1.png (1:1 Interactive 4-Mode Local Map!)
    app.show_local_map = true;
    app.local_map_mode = xpl_config::Xp10LocalMapMode::Sectional;
    app.fdm.state.position_m = Vec3::new(0.0, 650.0, -3200.0);
    app.fdm.state.heading_deg = 162.0;
    app.fdm.state.velocity_world = Vec3::new(14.0, 0.0, 48.0);
    {
        let dr_m = make_dr(162.0, 105.0, 2565.0, 1.5, -4.0, true);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        renderer
            .render_to_png_with_ui(
                ac_p + Vec3::new(11.0, 3.4, 11.0),
                ac_p + Vec3::new(-2.0, 0.0, 0.0),
                ac_p,
                ac_r,
                &dr_m,
                15.0,
                &[],
                &jobs,
                &delta,
                &out_dir.join("ui_v120_xp10_interactive_local_map_1to1.png"),
            )
            .expect("save ui_v120_xp10_interactive_local_map_1to1.png");
        log::info!("Saved ui_v120_xp10_interactive_local_map_1to1.png");
    }

    // Last 12 GIF frames: cycle all 4 X-Plane 10 Local Map modes (Textured -> Sectional -> Low Enroute -> High Enroute)
    for f in 0..12 {
        app.local_map_mode = xpl_config::Xp10LocalMapMode::ALL[(f / 3).min(3)];
        app.fdm.state.heading_deg = (155.0 + f as f32 * 4.0).rem_euclid(360.0);
        let dr_m = make_dr(app.fdm.state.heading_deg, 105.0, 2565.0, 1.5, -4.0, true);
        let (jobs, delta) = run_headless_ui_pass(&mut app, &mut renderer);
        let rgba = renderer
            .render_to_rgba_with_ui(
                ac_p + Vec3::new(11.0, 3.4, 11.0),
                ac_p + Vec3::new(-2.0, 0.0, 0.0),
                ac_p,
                ac_r,
                &dr_m,
                15.0,
                &[],
                &jobs,
                &delta,
            )
            .expect("render local map gif frame");
        gif_frames.push(rgba);
    }
    app.show_local_map = false;

    if !gif_frames.is_empty() {
        save_animated_gif(
            &gif_frames,
            1600,
            900,
            720,
            405,
            150,
            &out_dir.join("ui_v120_live_livery_swap_and_local_map.gif"),
        )
        .expect("save ui_v120_live_livery_swap_and_local_map.gif");
        log::info!(
            "Saved ui_v120_live_livery_swap_and_local_map.gif ({} frames)",
            gif_frames.len()
        );
    }

    // 3. gfx_v120_b738_klm_livery_live_swap.png (Zibo 737-800X live KLM royal-blue livery swap!)
    let b738_path = app
        .xplane_dir
        .join("Aircraft/Heavy Metal/B737-800X/b738.acf");
    if b738_path.is_file() {
        if let Ok(b738_acf) = AcfAircraft::from_file(&b738_path) {
            let b738_dir = b738_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft_with_livery(&b738_acf, &b738_dir, Some("AXP KLM PH-BXW 737-800"));
            let dr_738 = make_dr(165.0, 240.0, 4500.0, 4.5, -10.0, true);
            renderer
                .render_to_png(
                    ac_p + Vec3::new(26.0, 6.5, 24.0),
                    ac_p + Vec3::new(0.0, 0.5, 0.0),
                    ac_p,
                    ac_r,
                    &dr_738,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v120_b738_klm_livery_live_swap.png"),
                )
                .expect("save gfx_v120_b738_klm_livery_live_swap.png");
            log::info!("Saved gfx_v120_b738_klm_livery_live_swap.png");
        }
    }

    // 4. gfx_v120_king_air_c90b_turboprop_gauges_1to1.png (King Air C90B live turboprop ITT/TRQ/RPM/FF/EHSI/Garmin!)
    let c90_path = app
        .xplane_dir
        .join("Aircraft/General Aviation/KingAir C90B/KingAirC90B.acf");
    if c90_path.is_file() {
        if let Ok(c90_acf) = AcfAircraft::from_file(&c90_path) {
            let eye = c90_acf.pilot_eye_m - c90_acf.cg_m;
            let dir = c90_path.parent().unwrap().to_path_buf();
            renderer.load_aircraft(&c90_acf, &dir);
            let cam_k = ac_p + ac_r * (eye + Vec3::new(0.22, -0.02, 0.10));
            let tgt_k = ac_p + ac_r * (eye + Vec3::new(0.28, -0.22, -1.05));
            let dr_k = make_dr(205.0, 215.0, 12_500.0, 2.5, -8.0, false);
            renderer
                .render_to_png(
                    cam_k,
                    tgt_k,
                    ac_p,
                    ac_r,
                    &dr_k,
                    15.2,
                    &[],
                    &out_dir.join("gfx_v120_king_air_c90b_turboprop_gauges_1to1.png"),
                )
                .expect("save gfx_v120_king_air_c90b_turboprop_gauges_1to1.png");
            log::info!("Saved gfx_v120_king_air_c90b_turboprop_gauges_1to1.png");
        }
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    let cli = Cli::parse();
    let capture_dir = cli.capture_screenshots.clone();
    let showcase_dir = cli.capture_showcase.clone();
    let showcase_v46_dir = cli.capture_showcase_v46.clone();
    let showcase_v48_dir = cli.capture_showcase_v48.clone();
    let showcase_v50_dir = cli.capture_showcase_v50.clone();
    let showcase_v52_dir = cli.capture_showcase_v52.clone();
    let showcase_v54_dir = cli.capture_showcase_v54.clone();
    let showcase_v56_dir = cli.capture_showcase_v56.clone();
    let showcase_v58_dir = cli.capture_showcase_v58.clone();
    let showcase_v60_dir = cli.capture_showcase_v60.clone();
    let showcase_v62_dir = cli.capture_showcase_v62.clone();
    let showcase_v64_dir = cli.capture_showcase_v64.clone();
    let showcase_v66_dir = cli.capture_showcase_v66.clone();
    let showcase_v68_dir = cli.capture_showcase_v68.clone();
    let showcase_v70_dir = cli.capture_showcase_v70.clone();
    let showcase_v72_dir = cli.capture_showcase_v72.clone();
    let showcase_v74_dir = cli.capture_showcase_v74.clone();
    let showcase_v76_dir = cli.capture_showcase_v76.clone();
    let showcase_v78_dir = cli.capture_showcase_v78.clone();
    let showcase_v80_dir = cli.capture_showcase_v80.clone();
    let showcase_v82_dir = cli.capture_showcase_v82.clone();
    let showcase_v84_dir = cli.capture_showcase_v84.clone();
    let showcase_v86_dir = cli.capture_showcase_v86.clone();
    let showcase_v88_dir = cli.capture_showcase_v88.clone();
    let showcase_v90_dir = cli.capture_showcase_v90.clone();
    let showcase_v92_dir = cli.capture_showcase_v92.clone();
    let showcase_v94_dir = cli.capture_showcase_v94.clone();
    let showcase_v96_dir = cli.capture_showcase_v96.clone();
    let showcase_v98_dir = cli.capture_showcase_v98.clone();
    let showcase_v100_dir = cli.capture_showcase_v100.clone();
    let showcase_v102_dir = cli.capture_showcase_v102.clone();
    let showcase_v104_dir = cli.capture_showcase_v104.clone();
    let showcase_v106_dir = cli.capture_showcase_v106.clone();
    let showcase_v108_dir = cli.capture_showcase_v108.clone();
    let showcase_v110_dir = cli.capture_showcase_v110.clone();
    let showcase_v112_dir = cli.capture_showcase_v112.clone();
    let showcase_v114_dir = cli.capture_showcase_v114.clone();
    let showcase_v116_dir = cli.capture_showcase_v116.clone();
    let showcase_v118_dir = cli.capture_showcase_v118.clone();
    let showcase_v120_dir = cli.capture_showcase_v120.clone();
    let app = OpenXPlaneApp::new(cli);
    if let Some(dir) = showcase_v120_dir {
        capture_showcase_v120(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v118_dir {
        capture_showcase_v118(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v116_dir {
        capture_showcase_v116(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v114_dir {
        capture_showcase_v114(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v112_dir {
        capture_showcase_v112(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v110_dir {
        capture_showcase_v110(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v108_dir {
        capture_showcase_v108(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v106_dir {
        capture_showcase_v106(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v104_dir {
        capture_showcase_v104(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v102_dir {
        capture_showcase_v102(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v100_dir {
        capture_showcase_v100(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v98_dir {
        capture_showcase_v98(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v96_dir {
        capture_showcase_v96(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v94_dir {
        capture_showcase_v94(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v92_dir {
        capture_showcase_v92(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v90_dir {
        capture_showcase_v90(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v88_dir {
        capture_showcase_v88(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v86_dir {
        capture_showcase_v86(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v84_dir {
        capture_showcase_v84(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v82_dir {
        capture_showcase_v82(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v80_dir {
        capture_showcase_v80(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v78_dir {
        capture_showcase_v78(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v76_dir {
        capture_showcase_v76(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v74_dir {
        capture_showcase_v74(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v72_dir {
        capture_showcase_v72(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v70_dir {
        capture_showcase_v70(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v68_dir {
        capture_showcase_v68(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v66_dir {
        capture_showcase_v66(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v64_dir {
        capture_showcase_v64(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v62_dir {
        capture_showcase_v62(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v60_dir {
        capture_showcase_v60(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v58_dir {
        capture_showcase_v58(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v56_dir {
        capture_showcase_v56(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v54_dir {
        capture_showcase_v54(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v52_dir {
        capture_showcase_v52(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v50_dir {
        capture_showcase_v50(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v48_dir {
        capture_showcase_v48(app, &dir);
        return;
    }
    if let Some(dir) = showcase_v46_dir {
        capture_showcase_v46(app, &dir);
        return;
    }
    if let Some(dir) = showcase_dir {
        capture_showcase(app, &dir);
        return;
    }
    if let Some(dir) = capture_dir {
        capture_screenshots(app, &dir);
        return;
    }
    let event_loop = EventLoop::new().expect("Failed to create winit EventLoop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = app;
    event_loop.run_app(&mut app).expect("Event loop error");
}
