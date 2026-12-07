//! Minimal X-Plane Plugin SDK (XPLM) C-ABI compatibility layer.
//!
//! Exposes core `XPLMDataAccess` and `XPLMProcessing` C-ABI symbols backed by
//! `xpl-dataref::DataRefStore`, allowing native plugins or Rust integrations to
//! read/write DataRefs and register flight-loop callbacks.

pub mod xlua;
pub use xlua::XluaRuntime;

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use xpl_dataref::DataRefStore;

pub type XPLMDataRef = *mut c_void;
pub type XPLMCommandRef = *mut c_void;
pub type XPLMObjectRef = *mut c_void;
pub type XPLMInstanceRef = *mut c_void;

/// XPLM 3.0 `XPLMDrawInfo_t` C-ABI struct for `XPLMInstanceSetPosition` (xPilot / Swift / BetterPushback).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct XPLMDrawInfo {
    pub struct_size: c_int,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: f32,
    pub heading: f32,
    pub roll: f32,
}

#[derive(Debug, Clone)]
pub struct PluginInstanceState {
    pub id: usize,
    pub obj_path: String,
    pub pos: XPLMDrawInfo,
}
pub type XPLMFlightLoopF = extern "C" fn(
    in_elapsed_since_last_call: f32,
    in_elapsed_time_since_last_flight_loop: f32,
    in_counter: c_int,
    in_refcon: *mut c_void,
) -> f32;

struct FlightLoopEntry {
    callback: XPLMFlightLoopF,
    refcon: usize,
    interval_sec: f32,
    accum_sec: f32,
}

pub type XPLMGetDatafF = Option<unsafe extern "C" fn(in_refcon: *mut c_void) -> f32>;
pub type XPLMSetDatafF = Option<unsafe extern "C" fn(in_refcon: *mut c_void, in_value: f32)>;

struct CustomDataAccessor {
    read_f: XPLMGetDatafF,
    write_f: XPLMSetDatafF,
    read_refcon: usize,
    write_refcon: usize,
}

struct XplmRuntime {
    store: DataRefStore,
    dirty_overrides: HashMap<String, f32>,
    handle_to_name: Vec<String>,
    name_to_handle: HashMap<String, usize>,
    custom_accessors: HashMap<usize, CustomDataAccessor>,
    cmd_handle_to_name: Vec<String>,
    cmd_name_to_handle: HashMap<String, usize>,
    pending_commands: Vec<String>,
    flight_loops: Vec<FlightLoopEntry>,
    loop_counter: i32,
    loaded_objects: Vec<String>,
    instances: HashMap<usize, PluginInstanceState>,
    next_instance_id: usize,
    origin_lat_deg: f64,
    origin_lon_deg: f64,
    origin_elev_m: f64,
    system_path: String,
    screen_w: i32,
    screen_h: i32,
    command_handlers: HashMap<usize, Vec<(XPLMCommandCallbackF, usize)>>,
    windows: HashMap<usize, PluginWindowState>,
    next_window_id: usize,
    draw_callbacks: Vec<(XPLMDrawCallbackF, c_int, c_int, usize)>,
    menus: HashMap<usize, PluginMenuState>,
    next_menu_id: usize,
    navaids: Vec<XplmNavEntry>,
    camera_pos: [f32; 7], // x, y, z, pitch, heading, roll, zoom
    terrain_base_y: f32,
    elapsed_sec: f32,
    hotkeys: HashMap<usize, (c_char, c_int)>,
    next_hotkey_id: usize,
    aircraft_models: Vec<(String, String)>, // (filename, full_path)
    spoken_strings: Vec<String>,
    plugin_enabled: bool,
    plugin_messages_sent: usize,
    key_sniffer_count: usize,
}

pub type XPLMHotKeyID = *mut c_void;
pub type XPLMHotKeyF = unsafe extern "C" fn(in_refcon: *mut c_void);

pub type XPLMProbeRef = *mut c_void;

#[repr(C)]
pub struct XPLMProbeInfoT {
    pub struct_size: c_int,
    pub location_x: f32,
    pub location_y: f32,
    pub location_z: f32,
    pub normal_x: f32,
    pub normal_y: f32,
    pub normal_z: f32,
    pub velocity_x: f32,
    pub velocity_y: f32,
    pub velocity_z: f32,
    pub is_wet: c_int,
}

#[repr(C)]
pub struct XPLMCameraPositionT {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: f32,
    pub heading: f32,
    pub roll: f32,
    pub zoom: f32,
}

pub type XPLMMenuID = *mut c_void;
pub type XPLMNavRef = c_int;
pub type XPLMMenuHandlerF = unsafe extern "C" fn(in_menu_ref: *mut c_void, in_item_ref: *mut c_void);

#[derive(Debug, Clone)]
pub struct PluginMenuState {
    pub name: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct XplmNavEntry {
    pub nav_type: i32,
    pub lat: f32,
    pub lon: f32,
    pub elev_m: f32,
    pub freq_khz: i32,
    pub ident: String,
    pub name: String,
}

pub type XPLMCommandCallbackF =
    unsafe extern "C" fn(in_command: XPLMCommandRef, in_phase: c_int, in_refcon: *mut c_void) -> c_int;
pub type XPLMDrawCallbackF =
    unsafe extern "C" fn(in_phase: c_int, in_is_before: c_int, in_refcon: *mut c_void) -> c_int;
pub type XPLMWindowID = *mut c_void;

#[derive(Debug, Clone, Copy)]
struct PluginWindowState {
    left: c_int,
    top: c_int,
    right: c_int,
    bottom: c_int,
    visible: bool,
}

#[repr(C)]
pub struct XPLMCreateWindowT {
    pub struct_size: c_int,
    pub left: c_int,
    pub top: c_int,
    pub right: c_int,
    pub bottom: c_int,
    pub visible: c_int,
    pub draw_window_func: *const c_void,
    pub handle_mouse_click_func: *const c_void,
    pub handle_key_func: *const c_void,
    pub handle_cursor_func: *const c_void,
    pub handle_mouse_wheel_func: *const c_void,
    pub refcon: *mut c_void,
}

impl XplmRuntime {
    fn new() -> Self {
        Self {
            store: DataRefStore::new(),
            dirty_overrides: HashMap::new(),
            handle_to_name: Vec::new(),
            name_to_handle: HashMap::new(),
            custom_accessors: HashMap::new(),
            cmd_handle_to_name: Vec::new(),
            cmd_name_to_handle: HashMap::new(),
            pending_commands: Vec::new(),
            flight_loops: Vec::new(),
            loop_counter: 0,
            loaded_objects: Vec::new(),
            instances: HashMap::new(),
            next_instance_id: 1,
            origin_lat_deg: 47.449,
            origin_lon_deg: -122.309,
            origin_elev_m: 132.0,
            system_path: String::new(),
            screen_w: 1600,
            screen_h: 900,
            command_handlers: HashMap::new(),
            windows: HashMap::new(),
            next_window_id: 1,
            draw_callbacks: Vec::new(),
            menus: HashMap::new(),
            next_menu_id: 2,
            navaids: Vec::new(),
            camera_pos: [0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            terrain_base_y: 0.0,
            elapsed_sec: 0.0,
            hotkeys: HashMap::new(),
            next_hotkey_id: 1,
            aircraft_models: vec![(
                "Cessna_172SP.acf".to_string(),
                "Aircraft/General Aviation/Cessna 172SP/Cessna_172SP.acf".to_string(),
            )],
            spoken_strings: Vec::new(),
            plugin_enabled: true,
            plugin_messages_sent: 0,
            key_sniffer_count: 0,
        }
    }
}

pub fn plugin_messages_count() -> usize {
    runtime().lock().map(|rt| rt.plugin_messages_sent).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn XPLMSendMessageToPlugin(_in_plugin: c_int, _in_message: c_int, _in_param: *mut c_void) {
    if let Ok(mut rt) = runtime().lock() {
        rt.plugin_messages_sent += 1;
    }
}

#[no_mangle]
pub extern "C" fn XPLMRegisterKeySniffer(
    _in_callback: *const c_void,
    _in_before_windows: c_int,
    _in_refcon: *mut c_void,
) -> c_int {
    if let Ok(mut rt) = runtime().lock() {
        rt.key_sniffer_count += 1;
    }
    1
}

#[no_mangle]
pub extern "C" fn XPLMUnregisterKeySniffer(
    _in_callback: *const c_void,
    _in_before_windows: c_int,
    _in_refcon: *mut c_void,
) -> c_int {
    if let Ok(mut rt) = runtime().lock() {
        rt.key_sniffer_count = rt.key_sniffer_count.saturating_sub(1);
    }
    1
}

#[no_mangle]
pub extern "C" fn XPLMGetLanguage() -> c_int {
    1 // xplm_Language_English
}

#[derive(Debug, Clone)]
struct XplmFmsEntry {
    nav_type: c_int,
    id: String,
    nav_ref: c_int,
    altitude_ft: c_int,
    lat: f32,
    lon: f32,
}

static FMS_ENTRIES: OnceLock<Mutex<Vec<XplmFmsEntry>>> = OnceLock::new();

fn fms_entries() -> &'static Mutex<Vec<XplmFmsEntry>> {
    FMS_ENTRIES.get_or_init(|| {
        Mutex::new(vec![
            XplmFmsEntry { nav_type: 1, id: "KSEA".to_string(), nav_ref: 0, altitude_ft: 433, lat: 47.449, lon: -122.309 },
            XplmFmsEntry { nav_type: 512, id: "SEA".to_string(), nav_ref: 1, altitude_ft: 5000, lat: 47.435, lon: -122.310 },
            XplmFmsEntry { nav_type: 512, id: "PAE".to_string(), nav_ref: 2, altitude_ft: 10000, lat: 47.920, lon: -122.278 },
            XplmFmsEntry { nav_type: 1, id: "KPDX".to_string(), nav_ref: 3, altitude_ft: 31, lat: 45.589, lon: -122.597 },
        ])
    })
}

#[no_mangle]
pub extern "C" fn XPLMCountFMSEntries() -> c_int {
    fms_entries().lock().map(|v| v.len() as c_int).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn XPLMGetDisplayedFMSEntry() -> c_int {
    0
}

#[no_mangle]
pub extern "C" fn XPLMGetDestinationFMSEntry() -> c_int {
    1
}

/// XPLM Navigation `XPLMGetFMSEntryInfo` — reads FMS waypoint metadata, altitude, and lat/lon.
///
/// # Safety
/// Non-null output pointers must be valid and writable.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetFMSEntryInfo(
    in_index: c_int,
    out_type: *mut c_int,
    out_id: *mut c_char,
    out_ref: *mut c_int,
    out_altitude: *mut c_int,
    out_lat: *mut f32,
    out_lon: *mut f32,
) {
    let Ok(list) = fms_entries().lock() else { return };
    let Some(entry) = list.get(in_index as usize) else { return };
    if !out_type.is_null() { *out_type = entry.nav_type; }
    if !out_ref.is_null() { *out_ref = entry.nav_ref; }
    if !out_altitude.is_null() { *out_altitude = entry.altitude_ft; }
    if !out_lat.is_null() { *out_lat = entry.lat; }
    if !out_lon.is_null() { *out_lon = entry.lon; }
    if !out_id.is_null() {
        let bytes = entry.id.as_bytes();
        let n = bytes.len().min(31);
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out_id, n);
        *out_id.add(n) = 0;
    }
}

#[no_mangle]
pub extern "C" fn XPLMSetFMSEntryInfo(in_index: c_int, in_ref: c_int, in_altitude: c_int) {
    if let Ok(mut list) = fms_entries().lock() {
        let idx = in_index.max(0) as usize;
        if idx >= list.len() {
            list.resize(
                idx + 1,
                XplmFmsEntry { nav_type: 2048, id: "WPT".to_string(), nav_ref: in_ref, altitude_ft: in_altitude, lat: 47.45, lon: -122.31 },
            );
        } else {
            list[idx].nav_ref = in_ref;
            list[idx].altitude_ft = in_altitude;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMSetFMSEntryLatLon(in_index: c_int, in_lat: f32, in_lon: f32, in_altitude: c_int) {
    if let Ok(mut list) = fms_entries().lock() {
        let idx = in_index.max(0) as usize;
        if idx >= list.len() {
            list.resize(
                idx + 1,
                XplmFmsEntry { nav_type: 2048, id: "LATLON".to_string(), nav_ref: -1, altitude_ft: in_altitude, lat: in_lat, lon: in_lon },
            );
        } else {
            list[idx].nav_type = 2048;
            list[idx].id = "LATLON".to_string();
            list[idx].lat = in_lat;
            list[idx].lon = in_lon;
            list[idx].altitude_ft = in_altitude;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMClearFMSEntry(in_index: c_int) {
    if let Ok(mut list) = fms_entries().lock() {
        let idx = in_index as usize;
        if idx < list.len() {
            list.remove(idx);
        }
    }
}

pub type XPLMMapLayerID = *mut c_void;
pub type XPLMMapProjectionID = *mut c_void;

static NEXT_MAP_LAYER_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

#[no_mangle]
pub extern "C" fn XPLMCreateMapLayer(_in_params: *const c_void) -> XPLMMapLayerID {
    NEXT_MAP_LAYER_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst) as XPLMMapLayerID
}

#[no_mangle]
pub extern "C" fn XPLMDestroyMapLayer(in_layer: XPLMMapLayerID) -> c_int {
    if in_layer.is_null() { 0 } else { 1 }
}

/// XPLM 3.0 `XPLMMapExists` — returns `1` for standard X-Plane map identifiers (`XPLM_MAP_USER_INTERFACE`, `XPLM_MAP_IOS`).
///
/// # Safety
/// `in_map_identifier` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMMapExists(in_map_identifier: *const c_char) -> c_int {
    if in_map_identifier.is_null() {
        return 0;
    }
    let Ok(s) = CStr::from_ptr(in_map_identifier).to_str() else { return 0 };
    if s == "XPLM_MAP_USER_INTERFACE" || s == "XPLM_MAP_IOS" { 1 } else { 0 }
}

/// XPLM 3.0 `XPLMMapProject` — projects WGS84 `(lat, lon)` into local ENU map coordinates `(x, y)` centered on KSEA.
///
/// # Safety
/// `out_x` and `out_y` must be non-null writable pointers.
#[no_mangle]
pub unsafe extern "C" fn XPLMMapProject(
    _projection: XPLMMapProjectionID,
    latitude: f64,
    longitude: f64,
    out_x: *mut f32,
    out_y: *mut f32,
) {
    const ORIGIN_LAT: f64 = 47.449;
    const ORIGIN_LON: f64 = -122.309;
    let x = ((longitude - ORIGIN_LON) * 111_320.0 * ORIGIN_LAT.to_radians().cos()) as f32;
    let y = ((latitude - ORIGIN_LAT) * 111_320.0) as f32;
    if !out_x.is_null() { *out_x = x; }
    if !out_y.is_null() { *out_y = y; }
}

/// XPLM 3.0 `XPLMMapUnproject` — inverse of `XPLMMapProject`.
///
/// # Safety
/// `out_latitude` and `out_longitude` must be non-null writable pointers.
#[no_mangle]
pub unsafe extern "C" fn XPLMMapUnproject(
    _projection: XPLMMapProjectionID,
    map_x: f32,
    map_y: f32,
    out_latitude: *mut f64,
    out_longitude: *mut f64,
) {
    const ORIGIN_LAT: f64 = 47.449;
    const ORIGIN_LON: f64 = -122.309;
    let lat = ORIGIN_LAT + (map_y as f64) / 111_320.0;
    let lon = ORIGIN_LON + (map_x as f64) / (111_320.0 * ORIGIN_LAT.to_radians().cos());
    if !out_latitude.is_null() { *out_latitude = lat; }
    if !out_longitude.is_null() { *out_longitude = lon; }
}

// ---------------------------------------------------------------------------
// XPWidgets Core C-ABI (XPCreateWidget, XPDestroyWidget, Show/Hide, Descriptor, Properties)
// ---------------------------------------------------------------------------

pub type XPWidgetID = *mut c_void;

#[derive(Debug, Clone)]
struct XpWidgetRecord {
    visible: bool,
    descriptor: String,
    properties: HashMap<c_int, isize>,
}

static XP_WIDGETS: OnceLock<Mutex<HashMap<usize, XpWidgetRecord>>> = OnceLock::new();
static NEXT_WIDGET_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

fn xp_widgets() -> &'static Mutex<HashMap<usize, XpWidgetRecord>> {
    XP_WIDGETS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `XPCreateWidget` — creates a native XPWidgets UI node (window, button, text field, subwindow).
///
/// # Safety
/// `in_descriptor` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPCreateWidget(
    _in_left: c_int,
    _in_top: c_int,
    _in_right: c_int,
    _in_bottom: c_int,
    in_visible: c_int,
    in_descriptor: *const c_char,
    _in_is_root: c_int,
    _in_container: XPWidgetID,
    _in_class: c_int,
) -> XPWidgetID {
    let desc = if in_descriptor.is_null() {
        String::new()
    } else {
        CStr::from_ptr(in_descriptor).to_string_lossy().into_owned()
    };
    let id = NEXT_WIDGET_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut map) = xp_widgets().lock() {
        map.insert(
            id,
            XpWidgetRecord {
                visible: in_visible != 0,
                descriptor: desc,
                properties: HashMap::new(),
            },
        );
    }
    id as XPWidgetID
}

#[no_mangle]
pub extern "C" fn XPDestroyWidget(in_widget: XPWidgetID, _in_destroy_children: c_int) {
    if let Ok(mut map) = xp_widgets().lock() {
        map.remove(&(in_widget as usize));
    }
}

#[no_mangle]
pub extern "C" fn XPShowWidget(in_widget: XPWidgetID) {
    if let Ok(mut map) = xp_widgets().lock() {
        if let Some(w) = map.get_mut(&(in_widget as usize)) {
            w.visible = true;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPHideWidget(in_widget: XPWidgetID) {
    if let Ok(mut map) = xp_widgets().lock() {
        if let Some(w) = map.get_mut(&(in_widget as usize)) {
            w.visible = false;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPIsWidgetVisible(in_widget: XPWidgetID) -> c_int {
    xp_widgets()
        .lock()
        .ok()
        .and_then(|m| m.get(&(in_widget as usize)).map(|w| if w.visible { 1 } else { 0 }))
        .unwrap_or(0)
}

/// `XPSetWidgetDescriptor` — updates a widget's caption/text.
///
/// # Safety
/// `in_descriptor` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPSetWidgetDescriptor(in_widget: XPWidgetID, in_descriptor: *const c_char) {
    if in_descriptor.is_null() {
        return;
    }
    let desc = CStr::from_ptr(in_descriptor).to_string_lossy().into_owned();
    if let Ok(mut map) = xp_widgets().lock() {
        if let Some(w) = map.get_mut(&(in_widget as usize)) {
            w.descriptor = desc;
        }
    }
}

/// `XPGetWidgetDescriptor` — copies a widget's caption/text into `out_descriptor`.
///
/// # Safety
/// `out_descriptor` must be null or writable for `in_max_desc_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn XPGetWidgetDescriptor(
    in_widget: XPWidgetID,
    out_descriptor: *mut c_char,
    in_max_desc_length: c_int,
) -> c_int {
    let Ok(map) = xp_widgets().lock() else { return 0 };
    let Some(w) = map.get(&(in_widget as usize)) else { return 0 };
    let bytes = w.descriptor.as_bytes();
    if !out_descriptor.is_null() && in_max_desc_length > 0 {
        let n = bytes.len().min((in_max_desc_length - 1) as usize);
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out_descriptor, n);
        *out_descriptor.add(n) = 0;
    }
    bytes.len() as c_int
}

#[no_mangle]
pub extern "C" fn XPSetWidgetProperty(in_widget: XPWidgetID, in_property: c_int, in_value: isize) {
    if let Ok(mut map) = xp_widgets().lock() {
        if let Some(w) = map.get_mut(&(in_widget as usize)) {
            w.properties.insert(in_property, in_value);
        }
    }
}

/// `XPGetWidgetProperty` — reads an integer/pointer property from an XPWidget.
///
/// # Safety
/// `in_exists` may be null or a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn XPGetWidgetProperty(
    in_widget: XPWidgetID,
    in_property: c_int,
    in_exists: *mut c_int,
) -> isize {
    let Ok(map) = xp_widgets().lock() else {
        if !in_exists.is_null() { *in_exists = 0; }
        return 0;
    };
    if let Some(val) = map.get(&(in_widget as usize)).and_then(|w| w.properties.get(&in_property).copied()) {
        if !in_exists.is_null() { *in_exists = 1; }
        val
    } else {
        if !in_exists.is_null() { *in_exists = 0; }
        0
    }
}

pub type XPLMFlightLoopID = *mut c_void;

#[repr(C)]
pub struct XPLMCreateFlightLoopT {
    pub struct_size: c_int,
    pub phase: c_int,
    pub callback_func: XPLMFlightLoopF,
    pub refcon: *mut c_void,
}

/// XPLM Processing 2.10+ `XPLMCreateFlightLoop` (used by AviTab, BetterPushback, xPilot, WebFMC).
///
/// # Safety
/// `in_params` must be null or point to a valid `XPLMCreateFlightLoopT`.
#[no_mangle]
pub unsafe extern "C" fn XPLMCreateFlightLoop(in_params: *const XPLMCreateFlightLoopT) -> XPLMFlightLoopID {
    if in_params.is_null() {
        return std::ptr::null_mut();
    }
    let p = &*in_params;
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    rt.flight_loops.push(FlightLoopEntry {
        callback: p.callback_func,
        interval_sec: 0.0, // inactive until scheduled
        accum_sec: 0.0,
        refcon: p.refcon as usize,
    });
    rt.flight_loops.len() as XPLMFlightLoopID
}

#[no_mangle]
pub extern "C" fn XPLMScheduleFlightLoop(
    in_flight_loop_id: XPLMFlightLoopID,
    in_interval: f32,
    _in_relative_to_now: c_int,
) {
    let idx = in_flight_loop_id as usize;
    if idx == 0 {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        if let Some(entry) = rt.flight_loops.get_mut(idx - 1) {
            entry.interval_sec = in_interval;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMDestroyFlightLoop(in_flight_loop_id: XPLMFlightLoopID) {
    let idx = in_flight_loop_id as usize;
    if idx == 0 {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        if let Some(entry) = rt.flight_loops.get_mut(idx - 1) {
            entry.interval_sec = 0.0;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMGetDirectorySeparator() -> *const c_char {
    c"/".as_ptr()
}

/// XPLM Utilities `XPLMGetPrefsPath`.
///
/// # Safety
/// `out_file_name` must be null or point to a writable buffer of at least 512 bytes.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetPrefsPath(out_file_name: *mut c_char) {
    if out_file_name.is_null() {
        return;
    }
    let sys = runtime().lock().map(|rt| rt.system_path.clone()).unwrap_or_default();
    let prefs = format!("{sys}Output/preferences/X-Plane.prf");
    let b = prefs.as_bytes();
    let n = b.len().min(510);
    std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, out_file_name, n);
    *out_file_name.add(n) = 0;
}

/// XPLM Plugin `XPLMGetPluginInfo`.
///
/// # Safety
/// Any non-null output buffer must be at least 256 bytes.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetPluginInfo(
    _in_plugin: c_int,
    out_name: *mut c_char,
    out_file_path: *mut c_char,
    out_signature: *mut c_char,
    out_description: *mut c_char,
) {
    let write_c = |dst: *mut c_char, s: &str| {
        if !dst.is_null() {
            let b = s.as_bytes();
            let n = b.len().min(255);
            std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, dst, n);
            *dst.add(n) = 0;
        }
    };
    write_c(out_name, "OpenXPlane Core XPLM");
    write_c(out_file_path, "Resources/plugins/openxplane.xpl");
    write_c(out_signature, "org.openxplane.xplm");
    write_c(out_description, "Clean-room XPLM 3.03 compatibility runtime");
}

#[no_mangle]
pub extern "C" fn XPLMIsPluginEnabled(_in_plugin: c_int) -> c_int {
    if runtime().lock().map(|rt| rt.plugin_enabled).unwrap_or(true) {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn XPLMEnablePlugin(_in_plugin: c_int) -> c_int {
    if let Ok(mut rt) = runtime().lock() {
        rt.plugin_enabled = true;
    }
    1
}

#[no_mangle]
pub extern "C" fn XPLMDisablePlugin(_in_plugin: c_int) {
    if let Ok(mut rt) = runtime().lock() {
        rt.plugin_enabled = false;
    }
}

#[no_mangle]
pub extern "C" fn XPLMReloadPlugins() {}

/// Drain all ATC/plugin speech strings queued via `XPLMSpeakString`.
pub fn drain_spoken_strings() -> Vec<String> {
    runtime()
        .lock()
        .map(|mut rt| std::mem::take(&mut rt.spoken_strings))
        .unwrap_or_default()
}

/// XPLM Utilities `XPLMSpeakString`.
///
/// # Safety
/// `in_string` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMSpeakString(in_string: *const c_char) {
    if in_string.is_null() {
        return;
    }
    if let Ok(s) = CStr::from_ptr(in_string).to_str() {
        if let Ok(mut rt) = runtime().lock() {
            rt.spoken_strings.push(s.to_string());
        }
    }
}

/// XPLM Planes `XPLMCountAircraft`.
///
/// # Safety
/// Non-null output pointers must be valid for writing a `c_int`.
#[no_mangle]
pub unsafe extern "C" fn XPLMCountAircraft(
    out_total_aircraft: *mut c_int,
    out_active_aircraft: *mut c_int,
    out_controller: *mut c_int,
) {
    let n = runtime().lock().map(|rt| rt.aircraft_models.len() as c_int).unwrap_or(1);
    if !out_total_aircraft.is_null() {
        *out_total_aircraft = n;
    }
    if !out_active_aircraft.is_null() {
        *out_active_aircraft = n;
    }
    if !out_controller.is_null() {
        *out_controller = 0; // XPLM_PLUGIN_XPLANE
    }
}

/// XPLM Planes `XPLMGetNthAircraftModel`.
///
/// # Safety
/// `out_file_name` (>= 256 bytes) and `out_path` (>= 512 bytes) must be null or valid writable buffers.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetNthAircraftModel(
    in_index: c_int,
    out_file_name: *mut c_char,
    out_path: *mut c_char,
) {
    if in_index < 0 {
        return;
    }
    let entry = runtime()
        .lock()
        .ok()
        .and_then(|rt| rt.aircraft_models.get(in_index as usize).cloned());
    if let Some((fname, fpath)) = entry {
        if !out_file_name.is_null() {
            let b = fname.as_bytes();
            let n = b.len().min(255);
            std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, out_file_name, n);
            *out_file_name.add(n) = 0;
        }
        if !out_path.is_null() {
            let b = fpath.as_bytes();
            let n = b.len().min(511);
            std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, out_path, n);
            *out_path.add(n) = 0;
        }
    }
}

/// XPLM Planes `XPLMSetAircraftModel`.
///
/// # Safety
/// `in_aircraft_path` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMSetAircraftModel(in_index: c_int, in_aircraft_path: *const c_char) {
    if in_index < 0 || in_aircraft_path.is_null() {
        return;
    }
    let Ok(p) = CStr::from_ptr(in_aircraft_path).to_str() else {
        return;
    };
    let fname = Path::new(p)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(p)
        .to_string();
    if let Ok(mut rt) = runtime().lock() {
        let idx = in_index as usize;
        if idx >= rt.aircraft_models.len() {
            rt.aircraft_models.resize(idx + 1, (String::new(), String::new()));
        }
        rt.aircraft_models[idx] = (fname, p.to_string());
    }
}

#[no_mangle]
pub extern "C" fn XPLMGetElapsedTime() -> f32 {
    runtime().lock().map(|rt| rt.elapsed_sec).unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn XPLMGetCycleNumber() -> c_int {
    runtime().lock().map(|rt| rt.loop_counter).unwrap_or(0)
}

/// XPLM Display `XPLMRegisterHotKey`.
///
/// # Safety
/// `in_description` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMRegisterHotKey(
    in_virtual_key: c_char,
    in_flags: c_int,
    _in_description: *const c_char,
    _in_callback: Option<XPLMHotKeyF>,
    _in_refcon: *mut c_void,
) -> XPLMHotKeyID {
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    let id = rt.next_hotkey_id;
    rt.next_hotkey_id += 1;
    rt.hotkeys.insert(id, (in_virtual_key, in_flags));
    id as XPLMHotKeyID
}

#[no_mangle]
pub extern "C" fn XPLMUnregisterHotKey(in_hot_key: XPLMHotKeyID) {
    let id = in_hot_key as usize;
    if let Ok(mut rt) = runtime().lock() {
        rt.hotkeys.remove(&id);
    }
}

#[no_mangle]
pub extern "C" fn XPLMCountHotKeys() -> c_int {
    runtime().lock().map(|rt| rt.hotkeys.len() as c_int).unwrap_or(0)
}

/// Update the active simulator camera pose exposed to plugins via `XPLMReadCameraPosition`.
pub fn set_xplm_camera_position(x: f32, y: f32, z: f32, pitch: f32, heading: f32, roll: f32, zoom: f32) {
    if let Ok(mut rt) = runtime().lock() {
        rt.camera_pos = [x, y, z, pitch, heading, roll, zoom];
    }
}

/// Update the local terrain ground elevation reference returned by `XPLMProbeTerrainXYZ`.
pub fn set_xplm_terrain_elevation(ground_y: f32) {
    if let Ok(mut rt) = runtime().lock() {
        rt.terrain_base_y = ground_y;
    }
}

#[no_mangle]
pub extern "C" fn XPLMCreateProbe(_in_probe_type: c_int) -> XPLMProbeRef {
    1 as XPLMProbeRef
}

#[no_mangle]
pub extern "C" fn XPLMDestroyProbe(_in_probe: XPLMProbeRef) {}

/// XPLM Scenery `XPLMProbeTerrainXYZ`: clamp plugin 3D objects/vehicles to ground elevation.
///
/// # Safety
/// `out_info` must be null or point to a valid writable `XPLMProbeInfoT`.
#[no_mangle]
pub unsafe extern "C" fn XPLMProbeTerrainXYZ(
    _in_probe: XPLMProbeRef,
    in_x: f32,
    _in_y: f32,
    in_z: f32,
    out_info: *mut XPLMProbeInfoT,
) -> c_int {
    if out_info.is_null() {
        return 1; // xplm_ProbeError
    }
    let gy = runtime().lock().map(|rt| rt.terrain_base_y).unwrap_or(0.0);
    let info = &mut *out_info;
    info.location_x = in_x;
    info.location_y = gy;
    info.location_z = in_z;
    info.normal_x = 0.0;
    info.normal_y = 1.0;
    info.normal_z = 0.0;
    info.velocity_x = 0.0;
    info.velocity_y = 0.0;
    info.velocity_z = 0.0;
    info.is_wet = 0;
    0 // xplm_ProbeHitTerrain
}

/// XPLM Camera `XPLMReadCameraPosition`.
///
/// # Safety
/// `out_camera_position` must be null or point to a valid writable `XPLMCameraPositionT`.
#[no_mangle]
pub unsafe extern "C" fn XPLMReadCameraPosition(out_camera_position: *mut XPLMCameraPositionT) {
    if out_camera_position.is_null() {
        return;
    }
    let c = runtime()
        .lock()
        .map(|rt| rt.camera_pos)
        .unwrap_or([0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    *out_camera_position = XPLMCameraPositionT {
        x: c[0],
        y: c[1],
        z: c[2],
        pitch: c[3],
        heading: c[4],
        roll: c[5],
        zoom: c[6],
    };
}

/// Populate the XPLM Navigation database (`XPLMFindNavAid` / `XPLMGetNavAidInfo`) from `earth_nav.dat`.
pub fn set_xplm_navaids(entries: Vec<XplmNavEntry>) {
    if let Ok(mut rt) = runtime().lock() {
        rt.navaids = entries;
    }
}

/// Return all plugin-registered menu titles & item labels for display in OpenXPlane's `Plugins` menu.
pub fn list_plugin_menus() -> Vec<PluginMenuState> {
    runtime()
        .lock()
        .map(|rt| rt.menus.values().cloned().collect())
        .unwrap_or_default()
}

#[no_mangle]
pub extern "C" fn XPLMFindPluginsMenu() -> XPLMMenuID {
    1 as XPLMMenuID
}

/// # Safety
/// `in_name` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMCreateMenu(
    in_name: *const c_char,
    _in_parent_menu: XPLMMenuID,
    _in_parent_item: c_int,
    _in_handler: Option<XPLMMenuHandlerF>,
    _in_menu_ref: *mut c_void,
) -> XPLMMenuID {
    let name = if in_name.is_null() {
        "Plugin".to_string()
    } else {
        CStr::from_ptr(in_name).to_str().unwrap_or("Plugin").to_string()
    };
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    let id = rt.next_menu_id;
    rt.next_menu_id += 1;
    rt.menus.insert(id, PluginMenuState { name, items: Vec::new() });
    id as XPLMMenuID
}

/// # Safety
/// `in_item_name` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMAppendMenuItem(
    in_menu: XPLMMenuID,
    in_item_name: *const c_char,
    _in_item_ref: *mut c_void,
    _in_deprecated: c_int,
) -> c_int {
    let id = in_menu as usize;
    let label = if in_item_name.is_null() {
        "Item".to_string()
    } else {
        CStr::from_ptr(in_item_name).to_str().unwrap_or("Item").to_string()
    };
    if let Ok(mut rt) = runtime().lock() {
        if let Some(m) = rt.menus.get_mut(&id) {
            m.items.push(label);
            return (m.items.len() - 1) as c_int;
        }
    }
    -1
}

#[no_mangle]
pub extern "C" fn XPLMAppendMenuSeparator(in_menu: XPLMMenuID) {
    let id = in_menu as usize;
    if let Ok(mut rt) = runtime().lock() {
        if let Some(m) = rt.menus.get_mut(&id) {
            m.items.push("---".to_string());
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMDestroyMenu(in_menu_id: XPLMMenuID) {
    let id = in_menu_id as usize;
    if let Ok(mut rt) = runtime().lock() {
        rt.menus.remove(&id);
    }
}

#[no_mangle]
pub extern "C" fn XPLMGetFirstNavAid() -> XPLMNavRef {
    runtime()
        .lock()
        .ok()
        .and_then(|rt| if rt.navaids.is_empty() { None } else { Some(0) })
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn XPLMGetNextNavAid(in_nav_aid_ref: XPLMNavRef) -> XPLMNavRef {
    if in_nav_aid_ref < 0 {
        return -1;
    }
    let next = (in_nav_aid_ref as usize) + 1;
    runtime()
        .lock()
        .ok()
        .and_then(|rt| if next < rt.navaids.len() { Some(next as c_int) } else { None })
        .unwrap_or(-1)
}

/// # Safety
/// `in_name_fragment` and `in_id_fragment` must be null or valid NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn XPLMFindNavAid(
    in_name_fragment: *const c_char,
    in_id_fragment: *const c_char,
    in_lat: *const f32,
    in_lon: *const f32,
    _in_frequency: *const c_int,
    in_type: c_int,
) -> XPLMNavRef {
    let id_q = if in_id_fragment.is_null() {
        None
    } else {
        CStr::from_ptr(in_id_fragment).to_str().ok().map(|s| s.to_ascii_uppercase())
    };
    let name_q = if in_name_fragment.is_null() {
        None
    } else {
        CStr::from_ptr(in_name_fragment).to_str().ok().map(|s| s.to_ascii_uppercase())
    };
    let ref_lat = if in_lat.is_null() { None } else { Some(*in_lat) };
    let ref_lon = if in_lon.is_null() { None } else { Some(*in_lon) };
    let Ok(rt) = runtime().lock() else {
        return -1;
    };
    let mut best: Option<(usize, f32)> = None;
    for (i, n) in rt.navaids.iter().enumerate() {
        if in_type != 0 && (n.nav_type & in_type) == 0 {
            continue;
        }
        if let Some(ref iq) = id_q {
            if !n.ident.to_ascii_uppercase().contains(iq) {
                continue;
            }
        }
        if let Some(ref nq) = name_q {
            if !n.name.to_ascii_uppercase().contains(nq) {
                continue;
            }
        }
        let d2 = match (ref_lat, ref_lon) {
            (Some(la), Some(lo)) => (n.lat - la).powi(2) + (n.lon - lo).powi(2),
            _ => 0.0,
        };
        if best.is_none_or(|(_, bd)| d2 < bd) {
            best = Some((i, d2));
        }
    }
    best.map(|(i, _)| i as c_int).unwrap_or(-1)
}

/// # Safety
/// Non-null output pointers must be valid for writing; `out_id` >= 32 bytes, `out_name` >= 256 bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn XPLMGetNavAidInfo(
    in_ref: XPLMNavRef,
    out_type: *mut c_int,
    out_latitude: *mut f32,
    out_longitude: *mut f32,
    out_height: *mut f32,
    out_frequency: *mut c_int,
    _out_heading: *mut f32,
    out_id: *mut c_char,
    out_name: *mut c_char,
    _out_reg: *mut c_char,
) {
    if in_ref < 0 {
        return;
    }
    let entry = runtime()
        .lock()
        .ok()
        .and_then(|rt| rt.navaids.get(in_ref as usize).cloned());
    let Some(n) = entry else {
        return;
    };
    if !out_type.is_null() {
        *out_type = n.nav_type;
    }
    if !out_latitude.is_null() {
        *out_latitude = n.lat;
    }
    if !out_longitude.is_null() {
        *out_longitude = n.lon;
    }
    if !out_height.is_null() {
        *out_height = n.elev_m;
    }
    if !out_frequency.is_null() {
        *out_frequency = n.freq_khz;
    }
    if !out_id.is_null() {
        let b = n.ident.as_bytes();
        let len = b.len().min(31);
        std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, out_id, len);
        *out_id.add(len) = 0;
    }
    if !out_name.is_null() {
        let b = n.name.as_bytes();
        let len = b.len().min(255);
        std::ptr::copy_nonoverlapping(b.as_ptr() as *const c_char, out_name, len);
        *out_name.add(len) = 0;
    }
}

/// Update the simulator viewport dimensions exposed to plugins via `XPLMGetScreenSize`.
pub fn set_xplm_screen_size(width: i32, height: i32) {
    if let Ok(mut rt) = runtime().lock() {
        rt.screen_w = width.max(1);
        rt.screen_h = height.max(1);
    }
}

/// XPLM Display `XPLMGetScreenSize`.
///
/// # Safety
/// `out_width` and `out_height` must be null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetScreenSize(out_width: *mut c_int, out_height: *mut c_int) {
    let (w, h) = runtime()
        .lock()
        .map(|rt| (rt.screen_w, rt.screen_h))
        .unwrap_or((1600, 900));
    if !out_width.is_null() {
        *out_width = w;
    }
    if !out_height.is_null() {
        *out_height = h;
    }
}

/// XPLM Display `XPLMCreateWindowEx` (used by AviTab, FlyWithLua, BetterPushback, xPilot).
///
/// # Safety
/// `in_params` must be null or point to a valid `XPLMCreateWindowT`.
#[no_mangle]
pub unsafe extern "C" fn XPLMCreateWindowEx(in_params: *const XPLMCreateWindowT) -> XPLMWindowID {
    if in_params.is_null() {
        return std::ptr::null_mut();
    }
    let p = &*in_params;
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    let id = rt.next_window_id;
    rt.next_window_id += 1;
    rt.windows.insert(
        id,
        PluginWindowState {
            left: p.left,
            top: p.top,
            right: p.right,
            bottom: p.bottom,
            visible: p.visible != 0,
        },
    );
    id as XPLMWindowID
}

#[no_mangle]
pub extern "C" fn XPLMDestroyWindow(in_window_id: XPLMWindowID) {
    let id = in_window_id as usize;
    if let Ok(mut rt) = runtime().lock() {
        rt.windows.remove(&id);
    }
}

#[no_mangle]
pub extern "C" fn XPLMSetWindowGeometry(
    in_window_id: XPLMWindowID,
    in_left: c_int,
    in_top: c_int,
    in_right: c_int,
    in_bottom: c_int,
) {
    let id = in_window_id as usize;
    if let Ok(mut rt) = runtime().lock() {
        if let Some(w) = rt.windows.get_mut(&id) {
            w.left = in_left;
            w.top = in_top;
            w.right = in_right;
            w.bottom = in_bottom;
        }
    }
}

/// # Safety
/// Any non-null output pointer must be valid for writing a `c_int`.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetWindowGeometry(
    in_window_id: XPLMWindowID,
    out_left: *mut c_int,
    out_top: *mut c_int,
    out_right: *mut c_int,
    out_bottom: *mut c_int,
) {
    let id = in_window_id as usize;
    let geom = runtime().lock().ok().and_then(|rt| rt.windows.get(&id).copied());
    if let Some(w) = geom {
        if !out_left.is_null() {
            *out_left = w.left;
        }
        if !out_top.is_null() {
            *out_top = w.top;
        }
        if !out_right.is_null() {
            *out_right = w.right;
        }
        if !out_bottom.is_null() {
            *out_bottom = w.bottom;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMSetWindowIsVisible(in_window_id: XPLMWindowID, in_is_visible: c_int) {
    let id = in_window_id as usize;
    if let Ok(mut rt) = runtime().lock() {
        if let Some(w) = rt.windows.get_mut(&id) {
            w.visible = in_is_visible != 0;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMRegisterCommandHandler(
    in_command: XPLMCommandRef,
    in_handler: XPLMCommandCallbackF,
    _in_before: c_int,
    in_refcon: *mut c_void,
) {
    let id = in_command as usize;
    if id == 0 {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        rt.command_handlers
            .entry(id)
            .or_default()
            .push((in_handler, in_refcon as usize));
    }
}

#[no_mangle]
pub extern "C" fn XPLMUnregisterCommandHandler(
    in_command: XPLMCommandRef,
    in_handler: XPLMCommandCallbackF,
    _in_before: c_int,
    in_refcon: *mut c_void,
) {
    let id = in_command as usize;
    if let Ok(mut rt) = runtime().lock() {
        if let Some(list) = rt.command_handlers.get_mut(&id) {
            list.retain(|&(cb, rc)| {
                !(std::ptr::fn_addr_eq(cb, in_handler) && rc == in_refcon as usize)
            });
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMRegisterDrawCallback(
    in_callback: XPLMDrawCallbackF,
    in_phase: c_int,
    in_wants_before: c_int,
    in_refcon: *mut c_void,
) -> c_int {
    if let Ok(mut rt) = runtime().lock() {
        rt.draw_callbacks
            .push((in_callback, in_phase, in_wants_before, in_refcon as usize));
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn XPLMUnregisterDrawCallback(
    in_callback: XPLMDrawCallbackF,
    in_phase: c_int,
    in_wants_before: c_int,
    in_refcon: *mut c_void,
) -> c_int {
    if let Ok(mut rt) = runtime().lock() {
        rt.draw_callbacks.retain(|&(cb, p, b, rc)| {
            !(std::ptr::fn_addr_eq(cb, in_callback)
                && p == in_phase
                && b == in_wants_before
                && rc == in_refcon as usize)
        });
        1
    } else {
        0
    }
}

/// Set the X-Plane installation root path returned to native plugins via `XPLMGetSystemPath`.
pub fn set_xplm_system_path(path: &Path) {
    if let Ok(mut rt) = runtime().lock() {
        let mut s = path.to_string_lossy().to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        rt.system_path = s;
    }
}

/// XPLM Utilities `XPLMGetSystemPath`: copy the X-Plane root path (with trailing `/`) into `out_path`.
///
/// # Safety
/// `out_path` must be null or point to a writable buffer of at least 512 bytes.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetSystemPath(out_path: *mut c_char) {
    if out_path.is_null() {
        return;
    }
    let path_str = runtime()
        .lock()
        .map(|rt| rt.system_path.clone())
        .unwrap_or_default();
    let bytes = path_str.as_bytes();
    let n = bytes.len().min(510);
    std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, out_path, n);
    *out_path.add(n) = 0;
}

/// XPLM Plugin `XPLMFindPluginBySignature`: return plugin ID (`-1` if not loaded).
///
/// # Safety
/// `in_signature` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMFindPluginBySignature(_in_signature: *const c_char) -> c_int {
    -1
}

/// XPLM DataAccess `XPLMRegisterDataAccessor`: register a plugin-owned custom DataRef with C callbacks.
///
/// # Safety
/// `in_data_name` must be a valid NUL-terminated C string; callback pointers must remain valid until unregistered.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn XPLMRegisterDataAccessor(
    in_data_name: *const c_char,
    _in_data_type: c_int,
    _in_is_writable: c_int,
    _in_read_int: *const c_void,
    _in_write_int: *const c_void,
    in_read_float: XPLMGetDatafF,
    in_write_float: XPLMSetDatafF,
    _in_read_double: *const c_void,
    _in_write_double: *const c_void,
    _in_read_int_array: *const c_void,
    _in_write_int_array: *const c_void,
    _in_read_float_array: *const c_void,
    _in_write_float_array: *const c_void,
    _in_read_data: *const c_void,
    _in_write_data: *const c_void,
    in_read_refcon: *mut c_void,
    in_write_refcon: *mut c_void,
) -> XPLMDataRef {
    let handle = XPLMFindDataRef(in_data_name);
    let id = handle as usize;
    if id == 0 {
        return std::ptr::null_mut();
    }
    if let Ok(mut rt) = runtime().lock() {
        rt.custom_accessors.insert(
            id,
            CustomDataAccessor {
                read_f: in_read_float,
                write_f: in_write_float,
                read_refcon: in_read_refcon as usize,
                write_refcon: in_write_refcon as usize,
            },
        );
    }
    handle
}

#[no_mangle]
pub extern "C" fn XPLMUnregisterDataAccessor(in_data_ref: XPLMDataRef) {
    let id = in_data_ref as usize;
    if let Ok(mut rt) = runtime().lock() {
        rt.custom_accessors.remove(&id);
    }
}

/// Set the local OpenGL/ENU world origin for `XPLMWorldToLocal` / `XPLMLocalToWorld`.
pub fn set_xplm_world_origin(lat_deg: f64, lon_deg: f64, elev_m: f64) {
    if let Ok(mut rt) = runtime().lock() {
        rt.origin_lat_deg = lat_deg;
        rt.origin_lon_deg = lon_deg;
        rt.origin_elev_m = elev_m;
    }
}

/// XPLM Graphics `XPLMWorldToLocal`: convert WGS-84 `(lat, lon, alt_m)` to local `(x, y, z)` meters.
///
/// # Safety
/// Output pointers must be valid, aligned, and writable (or null).
#[no_mangle]
pub unsafe extern "C" fn XPLMWorldToLocal(
    in_latitude: f64,
    in_longitude: f64,
    in_altitude: f64,
    out_x: *mut f64,
    out_y: *mut f64,
    out_z: *mut f64,
) {
    const EARTH_R: f64 = 6_378_137.0;
    let (lat0, lon0, elev0) = runtime()
        .lock()
        .map(|rt| (rt.origin_lat_deg, rt.origin_lon_deg, rt.origin_elev_m))
        .unwrap_or((47.449, -122.309, 132.0));
    let cos_lat = lat0.to_radians().cos().max(1e-4);
    let east = (in_longitude - lon0).to_radians() * cos_lat * EARTH_R;
    let north = (in_latitude - lat0).to_radians() * EARTH_R;
    let up = in_altitude - elev0;
    if !out_x.is_null() {
        *out_x = east;
    }
    if !out_y.is_null() {
        *out_y = up;
    }
    if !out_z.is_null() {
        *out_z = -north;
    }
}

/// XPLM Graphics `XPLMLocalToWorld`: convert local `(x, y, z)` meters to WGS-84 `(lat, lon, alt_m)`.
///
/// # Safety
/// Output pointers must be valid, aligned, and writable (or null).
#[no_mangle]
pub unsafe extern "C" fn XPLMLocalToWorld(
    in_x: f64,
    in_y: f64,
    in_z: f64,
    out_latitude: *mut f64,
    out_longitude: *mut f64,
    out_altitude: *mut f64,
) {
    const EARTH_R: f64 = 6_378_137.0;
    let (lat0, lon0, elev0) = runtime()
        .lock()
        .map(|rt| (rt.origin_lat_deg, rt.origin_lon_deg, rt.origin_elev_m))
        .unwrap_or((47.449, -122.309, 132.0));
    let cos_lat = lat0.to_radians().cos().max(1e-4);
    let lat = lat0 + ((-in_z) / EARTH_R).to_degrees();
    let lon = lon0 + (in_x / (EARTH_R * cos_lat)).to_degrees();
    let alt = elev0 + in_y;
    if !out_latitude.is_null() {
        *out_latitude = lat;
    }
    if !out_longitude.is_null() {
        *out_longitude = lon;
    }
    if !out_altitude.is_null() {
        *out_altitude = alt;
    }
}

fn runtime() -> &'static Mutex<XplmRuntime> {
    static RT: OnceLock<Mutex<XplmRuntime>> = OnceLock::new();
    RT.get_or_init(|| Mutex::new(XplmRuntime::new()))
}

/// Sync simulator `DataRefStore` into the XPLM runtime, execute registered plugin
/// flight-loop callbacks, and write any plugin modifications back into `store`.
pub fn tick_xplm(dt: f32, store: &mut DataRefStore) {
    let Ok(mut rt) = runtime().lock() else {
        return;
    };
    for (k, v) in store.iter() {
        rt.store.set(k, v);
    }
    let pending: Vec<(String, f32)> = rt.dirty_overrides.drain().collect();
    for (k, v) in pending {
        rt.store.set(&k, v);
    }
    rt.loop_counter += 1;
    let counter = rt.loop_counter;

    // Collect callbacks ready to fire (release lock before calling into C callback)
    let mut ready = Vec::new();
    for entry in &mut rt.flight_loops {
        if entry.interval_sec == 0.0 {
            continue;
        }
        entry.accum_sec += dt;
        let should_run = entry.interval_sec < 0.0 || entry.accum_sec >= entry.interval_sec;
        if should_run {
            let elapsed = entry.accum_sec;
            entry.accum_sec = 0.0;
            ready.push((entry.callback, entry.refcon, elapsed));
        }
    }
    drop(rt);

    for (cb, refcon, elapsed) in ready {
        let _next = cb(elapsed, dt, counter, refcon as *mut c_void);
    }

    if let Ok(mut rt) = runtime().lock() {
        for (k, v) in rt.dirty_overrides.drain() {
            store.set(&k, v);
        }
        for (k, v) in rt.store.iter() {
            store.set(k, v);
        }
    }
}

/// Return X-Plane 10.51 / XPLM 2.10 version numbers.
///
/// # Safety
/// Non-null output pointers must be valid, aligned, and writable.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetVersions(
    out_xplane_version: *mut c_int,
    out_xplm_version: *mut c_int,
    out_host_id: *mut c_int,
) {
    if !out_xplane_version.is_null() {
        *out_xplane_version = 10510; // X-Plane 10.51 compatible
    }
    if !out_xplm_version.is_null() {
        *out_xplm_version = 210; // XPLM 2.10
    }
    if !out_host_id.is_null() {
        *out_host_id = 1; // X-Plane
    }
}

/// Find or register a DataRef handle by NUL-terminated C string name.
///
/// # Safety
/// `in_name` must be null or point to a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMFindDataRef(in_name: *const c_char) -> XPLMDataRef {
    if in_name.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(name) = CStr::from_ptr(in_name).to_str() else {
        return std::ptr::null_mut();
    };
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    let id = if let Some(&existing) = rt.name_to_handle.get(name) {
        existing
    } else {
        let next_id = rt.handle_to_name.len() + 1; // 1-based non-null handle
        rt.handle_to_name.push(name.to_string());
        rt.name_to_handle.insert(name.to_string(), next_id);
        next_id
    };
    id as XPLMDataRef
}

#[no_mangle]
pub extern "C" fn XPLMGetDataf(in_data_ref: XPLMDataRef) -> f32 {
    let id = in_data_ref as usize;
    if id == 0 {
        return 0.0;
    }
    let custom = {
        let Ok(rt) = runtime().lock() else {
            return 0.0;
        };
        if let Some(acc) = rt.custom_accessors.get(&id) {
            acc.read_f.map(|rf| (rf, acc.read_refcon))
        } else {
            return rt
                .handle_to_name
                .get(id - 1)
                .map(|name| rt.store.get(name))
                .unwrap_or(0.0);
        }
    };
    if let Some((rf, rc)) = custom {
        unsafe { rf(rc as *mut c_void) }
    } else {
        0.0
    }
}

#[no_mangle]
pub extern "C" fn XPLMSetDataf(in_data_ref: XPLMDataRef, in_value: f32) {
    let id = in_data_ref as usize;
    if id == 0 {
        return;
    }
    let custom = {
        let Ok(mut rt) = runtime().lock() else {
            return;
        };
        if let Some(acc) = rt.custom_accessors.get(&id) {
            acc.write_f.map(|wf| (wf, acc.write_refcon))
        } else {
            if let Some(name) = rt.handle_to_name.get(id - 1).cloned() {
                rt.store.set(&name, in_value);
                rt.dirty_overrides.insert(name, in_value);
            }
            None
        }
    };
    if let Some((wf, rc)) = custom {
        unsafe { wf(rc as *mut c_void, in_value) };
    }
}

#[no_mangle]
pub extern "C" fn XPLMGetDatai(in_data_ref: XPLMDataRef) -> c_int {
    XPLMGetDataf(in_data_ref).round() as c_int
}

#[no_mangle]
pub extern "C" fn XPLMSetDatai(in_data_ref: XPLMDataRef, in_value: c_int) {
    XPLMSetDataf(in_data_ref, in_value as f32);
}

#[no_mangle]
pub extern "C" fn XPLMGetDatad(in_data_ref: XPLMDataRef) -> f64 {
    XPLMGetDataf(in_data_ref) as f64
}

#[no_mangle]
pub extern "C" fn XPLMSetDatad(in_data_ref: XPLMDataRef, in_value: f64) {
    XPLMSetDataf(in_data_ref, in_value as f32);
}

/// Read an array of float DataRef elements (`name[offset..offset+max]`).
///
/// # Safety
/// `out_values` must be null (to query size) or point to at least `in_max` writable `f32`s.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetDatavf(
    in_data_ref: XPLMDataRef,
    out_values: *mut f32,
    in_offset: c_int,
    in_max: c_int,
) -> c_int {
    let id = in_data_ref as usize;
    if id == 0 || in_offset < 0 || in_max <= 0 {
        return 0;
    }
    if out_values.is_null() {
        return 8;
    }
    let Ok(rt) = runtime().lock() else {
        return 0;
    };
    let Some(base) = rt.handle_to_name.get(id - 1) else {
        return 0;
    };
    let count = in_max.min(64);
    for i in 0..count {
        let key = format!("{base}[{}]", in_offset + i);
        *out_values.add(i as usize) = rt.store.get(&key);
    }
    count
}

/// Write an array of float DataRef elements (`name[offset..offset+count]`).
///
/// # Safety
/// `in_values` must point to at least `in_count` readable `f32`s.
#[no_mangle]
pub unsafe extern "C" fn XPLMSetDatavf(
    in_data_ref: XPLMDataRef,
    in_values: *const f32,
    in_offset: c_int,
    in_count: c_int,
) {
    let id = in_data_ref as usize;
    if id == 0 || in_values.is_null() || in_offset < 0 || in_count <= 0 {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        if let Some(base) = rt.handle_to_name.get(id - 1).cloned() {
            for i in 0..in_count.min(64) {
                let key = format!("{base}[{}]", in_offset + i);
                let v = *in_values.add(i as usize);
                rt.store.set(&key, v);
                rt.dirty_overrides.insert(key, v);
            }
        }
    }
}

/// Read an array of integer DataRef elements (`name[offset..offset+max]`).
///
/// # Safety
/// `out_values` must be null or point to at least `in_max` writable `c_int`s.
#[no_mangle]
pub unsafe extern "C" fn XPLMGetDatavi(
    in_data_ref: XPLMDataRef,
    out_values: *mut c_int,
    in_offset: c_int,
    in_max: c_int,
) -> c_int {
    let id = in_data_ref as usize;
    if id == 0 || in_offset < 0 || in_max <= 0 {
        return 0;
    }
    if out_values.is_null() {
        return 8;
    }
    let Ok(rt) = runtime().lock() else {
        return 0;
    };
    let Some(base) = rt.handle_to_name.get(id - 1) else {
        return 0;
    };
    let count = in_max.min(64);
    for i in 0..count {
        let key = format!("{base}[{}]", in_offset + i);
        *out_values.add(i as usize) = rt.store.get(&key).round() as c_int;
    }
    count
}

/// Write an array of integer DataRef elements.
///
/// # Safety
/// `in_values` must point to at least `in_count` readable `c_int`s.
#[no_mangle]
pub unsafe extern "C" fn XPLMSetDatavi(
    in_data_ref: XPLMDataRef,
    in_values: *const c_int,
    in_offset: c_int,
    in_count: c_int,
) {
    let id = in_data_ref as usize;
    if id == 0 || in_values.is_null() || in_offset < 0 || in_count <= 0 {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        if let Some(base) = rt.handle_to_name.get(id - 1).cloned() {
            for i in 0..in_count.min(64) {
                let key = format!("{base}[{}]", in_offset + i);
                let v = *in_values.add(i as usize) as f32;
                rt.store.set(&key, v);
                rt.dirty_overrides.insert(key, v);
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMGetDataRefTypes(_in_data_ref: XPLMDataRef) -> c_int {
    // xplmType_Int (1) | xplmType_Float (2) | xplmType_Double (4) | xplmType_FloatArray (8) | xplmType_IntArray (16)
    1 | 2 | 4 | 8 | 16
}

#[no_mangle]
pub extern "C" fn XPLMCanWriteDataRef(_in_data_ref: XPLMDataRef) -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn XPLMCommandBegin(in_command: XPLMCommandRef) {
    XPLMCommandOnce(in_command);
}

#[no_mangle]
pub extern "C" fn XPLMCommandEnd(_in_command: XPLMCommandRef) {}

/// Create or find a custom X-Plane command handle.
///
/// # Safety
/// `in_name` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMCreateCommand(
    in_name: *const c_char,
    _in_description: *const c_char,
) -> XPLMCommandRef {
    XPLMFindCommand(in_name)
}

/// Write a plugin debug message to OpenXPlane logs.
///
/// # Safety
/// `in_string` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMDebugString(in_string: *const c_char) {
    if !in_string.is_null() {
        if let Ok(s) = CStr::from_ptr(in_string).to_str() {
            eprintln!("[XPLM] {}", s.trim_end());
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMGetMyID() -> c_int {
    1
}

#[no_mangle]
pub extern "C" fn XPLMCountPlugins() -> c_int {
    1
}

/// XPLM 3.0 `XPLMLoadObject`: register an `.obj` path for plugin instancing (xPilot / Swift / BetterPushback).
///
/// # Safety
/// `in_path` must be null or a valid NUL-terminated C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMLoadObject(in_path: *const c_char) -> XPLMObjectRef {
    if in_path.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(path) = CStr::from_ptr(in_path).to_str() else {
        return std::ptr::null_mut();
    };
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    rt.loaded_objects.push(path.to_string());
    rt.loaded_objects.len() as XPLMObjectRef
}

/// XPLM 3.0 `XPLMCreateInstance`: instantiate a loaded `.obj` in the 3D world.
///
/// # Safety
/// `in_object` must be a valid handle returned by `XPLMLoadObject`.
#[no_mangle]
pub unsafe extern "C" fn XPLMCreateInstance(
    in_object: XPLMObjectRef,
    _in_datarefs: *const *const c_char,
) -> XPLMInstanceRef {
    let obj_id = in_object as usize;
    if obj_id == 0 {
        return std::ptr::null_mut();
    }
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    let Some(obj_path) = rt.loaded_objects.get(obj_id - 1).cloned() else {
        return std::ptr::null_mut();
    };
    let id = rt.next_instance_id;
    rt.next_instance_id += 1;
    rt.instances.insert(
        id,
        PluginInstanceState {
            id,
            obj_path,
            pos: XPLMDrawInfo::default(),
        },
    );
    id as XPLMInstanceRef
}

/// XPLM 3.0 `XPLMInstanceSetPosition`: update a plugin 3D object instance's world pose.
///
/// # Safety
/// `in_new_position` must be a valid non-null pointer to `XPLMDrawInfo`.
#[no_mangle]
pub unsafe extern "C" fn XPLMInstanceSetPosition(
    in_instance: XPLMInstanceRef,
    in_new_position: *const XPLMDrawInfo,
    _in_data: *const f32,
) {
    let id = in_instance as usize;
    if id == 0 || in_new_position.is_null() {
        return;
    }
    if let Ok(mut rt) = runtime().lock() {
        if let Some(inst) = rt.instances.get_mut(&id) {
            inst.pos = *in_new_position;
        }
    }
}

#[no_mangle]
pub extern "C" fn XPLMDestroyInstance(in_instance: XPLMInstanceRef) {
    let id = in_instance as usize;
    if let Ok(mut rt) = runtime().lock() {
        rt.instances.remove(&id);
    }
}

/// Snapshot all active XPLM 3.0 plugin 3D object instances for rendering.
pub fn list_plugin_instances() -> Vec<PluginInstanceState> {
    if let Ok(rt) = runtime().lock() {
        rt.instances.values().cloned().collect()
    } else {
        Vec::new()
    }
}

#[no_mangle]
pub extern "C" fn XPLMRegisterFlightLoopCallback(
    in_flight_loop: XPLMFlightLoopF,
    in_interval: f32,
    in_refcon: *mut c_void,
) {
    if let Ok(mut rt) = runtime().lock() {
        rt.flight_loops.push(FlightLoopEntry {
            callback: in_flight_loop,
            refcon: in_refcon as usize,
            interval_sec: in_interval,
            accum_sec: 0.0,
        });
    }
}

#[no_mangle]
pub extern "C" fn XPLMUnregisterFlightLoopCallback(
    in_flight_loop: XPLMFlightLoopF,
    in_refcon: *mut c_void,
) {
    if let Ok(mut rt) = runtime().lock() {
        let target_fn = in_flight_loop as usize;
        let target_rc = in_refcon as usize;
        rt.flight_loops
            .retain(|e| (e.callback as usize) != target_fn || e.refcon != target_rc);
    }
}

/// Find or register an X-Plane command handle by NUL-terminated C string name.
///
/// # Safety
/// `in_name` must be null or point to a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn XPLMFindCommand(in_name: *const c_char) -> XPLMCommandRef {
    if in_name.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(name) = CStr::from_ptr(in_name).to_str() else {
        return std::ptr::null_mut();
    };
    let Ok(mut rt) = runtime().lock() else {
        return std::ptr::null_mut();
    };
    let id = if let Some(&existing) = rt.cmd_name_to_handle.get(name) {
        existing
    } else {
        let next_id = rt.cmd_handle_to_name.len() + 1;
        rt.cmd_handle_to_name.push(name.to_string());
        rt.cmd_name_to_handle.insert(name.to_string(), next_id);
        next_id
    };
    id as XPLMCommandRef
}

#[no_mangle]
pub extern "C" fn XPLMCommandOnce(in_command: XPLMCommandRef) {
    let id = in_command as usize;
    if id == 0 {
        return;
    }
    let handlers = if let Ok(mut rt) = runtime().lock() {
        if let Some(name) = rt.cmd_handle_to_name.get(id - 1).cloned() {
            rt.pending_commands.push(name);
        }
        rt.command_handlers.get(&id).cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    for (cb, rc) in handlers {
        let cmd_handle = id as XPLMCommandRef;
        unsafe {
            cb(cmd_handle, 0, rc as *mut c_void);
            cb(cmd_handle, 2, rc as *mut c_void);
        }
    }
}

/// Drain all X-Plane commands triggered by plugins via `XPLMCommandOnce`.
pub fn take_pending_commands() -> Vec<String> {
    if let Ok(mut rt) = runtime().lock() {
        std::mem::take(&mut rt.pending_commands)
    } else {
        Vec::new()
    }
}

/// Official X-Plane 10 DataRef & Command registry parsed from `Resources/plugins/DataRefs.txt`
/// and `Resources/plugins/Commands.txt`.
#[derive(Debug, Default, Clone)]
pub struct XplmCatalog {
    pub datarefs: Vec<String>,
    pub commands: Vec<String>,
}

impl XplmCatalog {
    pub fn load_from_xplane(xplane_dir: &Path) -> Self {
        let mut cat = Self::default();
        let dr_path = xplane_dir.join("Resources/plugins/DataRefs.txt");
        if let Ok(raw) = fs::read(&dr_path) {
            for line in String::from_utf8_lossy(&raw).lines() {
                let t = line.trim();
                if t.starts_with("sim/") {
                    if let Some(name) = t.split_whitespace().next() {
                        cat.datarefs.push(name.to_string());
                    }
                }
            }
        }
        let cmd_path = xplane_dir.join("Resources/plugins/Commands.txt");
        if let Ok(raw) = fs::read(&cmd_path) {
            for line in String::from_utf8_lossy(&raw).lines() {
                let t = line.trim();
                if t.starts_with("sim/") {
                    if let Some(name) = t.split_whitespace().next() {
                        cat.commands.push(name.to_string());
                    }
                }
            }
        }
        cat
    }
}

/// Discover native `.xpl` plugins installed in `Resources/plugins/`.
pub fn discover_xpl_plugins(xplane_dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let root = xplane_dir.join("Resources/plugins");
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 3 {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, depth + 1, out);
            } else if p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("xpl"))
            {
                out.push(p);
            }
        }
    }
    walk(&root, 0, &mut found);
    found.sort();
    found
}

#[cfg(unix)]
extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

/// Status of an inspected `.xpl` native plugin binary on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStatus {
    /// Compatible architecture for this host (ready to load / loaded via `dlopen`).
    Compatible(String),
    /// Binary architecture does not match the current host CPU (e.g. `x86_64` on `arm64`).
    ArchMismatch(String),
    /// Non-native binary format (e.g. Windows PE `.xpl` or Linux ELF `.xpl`).
    UnsupportedFormat(String),
}

/// Metadata & compatibility report for a discovered `.xpl` plugin binary.
#[derive(Debug, Clone)]
pub struct LoadedPluginInfo {
    pub name: String,
    pub path: PathBuf,
    pub status: PluginStatus,
}

/// Inspect the binary header (Mach-O / ELF / PE) of a `.xpl` plugin file without executing it.
pub fn inspect_plugin_binary(path: &Path) -> PluginStatus {
    let Ok(bytes) = fs::read(path) else {
        return PluginStatus::UnsupportedFormat("unreadable".to_string());
    };
    if bytes.len() < 8 {
        return PluginStatus::UnsupportedFormat("truncated".to_string());
    }
    let magic_le = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let magic_be = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let cputype_le = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);

    let host_arch = std::env::consts::ARCH; // "aarch64" or "x86_64"
    match (magic_le, magic_be) {
        // 64-bit Mach-O little-endian
        (0xfeed_facf, _) => {
            let arch = match cputype_le {
                0x0100_000c => "aarch64",
                0x0100_0007 => "x86_64",
                _ => "mach-o-64",
            };
            if cfg!(target_os = "macos") && arch == host_arch {
                PluginStatus::Compatible(arch.to_string())
            } else {
                PluginStatus::ArchMismatch(format!("{arch} (host: {host_arch})"))
            }
        }
        // 32-bit Mach-O
        (0xfeed_face, _) => PluginStatus::ArchMismatch(format!("i386 32-bit (host: {host_arch})")),
        // Universal / Fat Mach-O
        (_, 0xcafe_babe) => {
            if cfg!(target_os = "macos") {
                PluginStatus::Compatible("universal-mach-o".to_string())
            } else {
                PluginStatus::UnsupportedFormat("macOS universal Mach-O".to_string())
            }
        }
        // Linux ELF
        (_, 0x7f45_4c46) => {
            if cfg!(target_os = "linux") {
                PluginStatus::Compatible("linux-elf".to_string())
            } else {
                PluginStatus::UnsupportedFormat("Linux ELF".to_string())
            }
        }
        // Windows PE ("MZ")
        _ if bytes[0] == b'M' && bytes[1] == b'Z' => {
            if cfg!(target_os = "windows") {
                PluginStatus::Compatible("windows-pe".to_string())
            } else {
                PluginStatus::UnsupportedFormat("Windows PE".to_string())
            }
        }
        _ => PluginStatus::UnsupportedFormat("unknown binary".to_string()),
    }
}

/// Discover and safely inspect all `.xpl` plugins in `Resources/plugins/`.
pub fn inspect_xpl_plugins(xplane_dir: &Path) -> Vec<LoadedPluginInfo> {
    discover_xpl_plugins(xplane_dir)
        .into_iter()
        .map(|path| {
            let name = path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .map(|parent| {
                    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("plugin.xpl");
                    format!("{parent}/{fname}")
                })
                .unwrap_or_else(|| path.display().to_string());
            let status = inspect_plugin_binary(&path);
            LoadedPluginInfo { name, path, status }
        })
        .collect()
}

/// Dynamically loaded native X-Plane `.xpl` plugin handle (POSIX `dlopen`).
pub struct LoadedXplPlugin {
    pub path: PathBuf,
    pub name: String,
    pub signature: String,
    pub description: String,
    #[cfg(unix)]
    handle: *mut c_void,
}

impl LoadedXplPlugin {
    /// Dynamically open a native `.xpl` plugin and invoke `XPluginStart`.
    ///
    /// # Safety
    /// Executes foreign C code inside the target shared library.
    #[cfg(unix)]
    pub unsafe fn load(path: &Path) -> Result<Self, String> {
        let cpath = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
        // RTLD_LAZY (1)
        let handle = dlopen(cpath.as_ptr(), 1);
        if handle.is_null() {
            return Err(format!("dlopen failed for {:?}", path));
        }
        let start_sym = CString::new("XPluginStart").unwrap();
        let start_ptr = dlsym(handle, start_sym.as_ptr());
        if start_ptr.is_null() {
            dlclose(handle);
            return Err("Missing XPluginStart symbol".to_string());
        }
        type StartFn = unsafe extern "C" fn(*mut c_char, *mut c_char, *mut c_char) -> c_int;
        let start_fn: StartFn = std::mem::transmute(start_ptr);
        let mut nbuf = [0u8; 256];
        let mut sbuf = [0u8; 256];
        let mut dbuf = [0u8; 256];
        let ok = start_fn(
            nbuf.as_mut_ptr() as *mut c_char,
            sbuf.as_mut_ptr() as *mut c_char,
            dbuf.as_mut_ptr() as *mut c_char,
        );
        if ok == 0 {
            dlclose(handle);
            return Err("XPluginStart returned 0".to_string());
        }
        let to_str = |b: &[u8]| {
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            String::from_utf8_lossy(&b[..end]).to_string()
        };
        Ok(Self {
            path: path.to_path_buf(),
            name: to_str(&nbuf),
            signature: to_str(&sbuf),
            description: to_str(&dbuf),
            handle,
        })
    }
}

#[cfg(unix)]
impl Drop for LoadedXplPlugin {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                dlclose(self.handle);
            }
        }
    }
}

/// Discover aircraft-specific custom DataRefs & Commands from `B738_Datarefs.txt`,
/// `B738_Commands.txt`, and `plugins/xlua/scripts/**/*.lua` (e.g. Zibo 737-800X `laminar/B738/*`),
/// pre-registering them into `DataRefStore` so 3D cockpit switches, knobs & displays resolve cleanly.
pub fn discover_aircraft_xlua_scripts(
    aircraft_dir: &Path,
    datarefs: &mut DataRefStore,
) -> (usize, usize) {
    let mut dr_count = 0usize;
    let mut cmd_count = 0usize;

    // 1) Parse aircraft *_Datarefs.txt / *_Commands.txt if present (e.g. Zibo B738_Datarefs.txt)
    if let Ok(entries) = fs::read_dir(aircraft_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                let lower = fname.to_ascii_lowercase();
                if lower.ends_with("datarefs.txt") {
                    if let Ok(raw) = fs::read(&p) {
                        for line in String::from_utf8_lossy(&raw).lines() {
                            if let Some(tok) = line.split_whitespace().next() {
                                if tok.contains('/') && !tok.starts_with('#') {
                                    datarefs.set(tok, 0.0);
                                    dr_count += 1;
                                }
                            }
                        }
                    }
                } else if lower.ends_with("commands.txt") {
                    if let Ok(raw) = fs::read(&p) {
                        for line in String::from_utf8_lossy(&raw).lines() {
                            if let Some(tok) = line.split_whitespace().next() {
                                if tok.contains('/') && !tok.starts_with('#') {
                                    cmd_count += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2) Recursively scan plugins/xlua/scripts/**/*.lua for create_dataref / create_command
    let xlua_dir = aircraft_dir.join("plugins/xlua/scripts");
    if xlua_dir.is_dir() {
        scan_xlua_dir(&xlua_dir, datarefs, &mut dr_count, &mut cmd_count);
    }

    // 3) Sane default flight-ready state for Zibo 737-800X stowed HUD, visible 3D yokes & powered avionics
    if dr_count > 0 {
        // In Zibo 738_cockpit_yokes.obj: ANIM_hide 0.0 0.5 / ANIM_show 0.5 1.0 sim/graphics/view/hide_yoke
        datarefs.set("sim/graphics/view/hide_yoke", 1.0);
        datarefs.set("laminar/B738/hud_disable", 1.0);
        datarefs.set("laminar/B738/hud_displ_disable", 1.0);
        datarefs.set("laminar/B738/hud_displ_vr_disable", 1.0);
        datarefs.set("laminar/B738/HUD/HUD_stow", 1.0);
        datarefs.set("laminar/B738/electric/dc_bus1_status", 1.0);
        datarefs.set("laminar/B738/electric/dc_bus2_status", 1.0);
        datarefs.set("laminar/B738/electric/ac_bus1_status", 1.0);
        datarefs.set("laminar/B738/electric/ac_bus2_status", 1.0);
    }

    (dr_count, cmd_count)
}

fn scan_xlua_dir(dir: &Path, datarefs: &mut DataRefStore, dr_count: &mut usize, cmd_count: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            scan_xlua_dir(&p, datarefs, dr_count, cmd_count);
        } else if p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("lua")).unwrap_or(false) {
            if let Ok(raw) = fs::read(&p) {
                for line in String::from_utf8_lossy(&raw).lines() {
                    if let Some(idx) = line.find("create_dataref(") {
                        if let Some(name) = extract_quoted_arg(&line[idx + "create_dataref(".len()..]) {
                            datarefs.set(name, 0.0);
                            *dr_count += 1;
                        }
                    } else if let Some(idx) = line.find("create_command(") {
                        if extract_quoted_arg(&line[idx + "create_command(".len()..]).is_some() {
                            *cmd_count += 1;
                        }
                    }
                }
            }
        }
    }
}

fn extract_quoted_arg(s: &str) -> Option<&str> {
    let start = s.find('"')? + 1;
    let rest = &s[start..];
    let end = rest.find('"')?;
    let val = &rest[..end];
    if val.contains('/') { Some(val) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    static LOOP_HITS: AtomicI32 = AtomicI32::new(0);

    extern "C" fn sample_plugin_loop(_: f32, _: f32, _: c_int, _: *mut c_void) -> f32 {
        LOOP_HITS.fetch_add(1, Ordering::SeqCst);
        -1.0
    }

    #[test]
    fn xplm_dataref_and_flight_loop_c_abi() {
        let mut xp_ver = 0;
        let mut xplm_ver = 0;
        let mut host_id = 0;
        unsafe { XPLMGetVersions(&mut xp_ver, &mut xplm_ver, &mut host_id) };
        assert_eq!(xp_ver, 10510);
        assert_eq!(xplm_ver, 210);

        let cname = CString::new("sim/flightmodel/position/indicated_airspeed").unwrap();
        let dr = unsafe { XPLMFindDataRef(cname.as_ptr()) };
        assert!(!dr.is_null());

        let mut store = DataRefStore::new();
        store.set("sim/flightmodel/position/indicated_airspeed", 82.5);
        XPLMRegisterFlightLoopCallback(sample_plugin_loop, -1.0, std::ptr::null_mut());
        tick_xplm(1.0 / 60.0, &mut store);

        assert!((XPLMGetDataf(dr) - 82.5).abs() < 1e-3);
        assert!(LOOP_HITS.load(Ordering::SeqCst) >= 1);

        XPLMSetDataf(dr, 95.0);
        tick_xplm(1.0 / 60.0, &mut store);
        assert!((store.get("sim/flightmodel/position/indicated_airspeed") - 95.0).abs() < 1e-3);

        XPLMUnregisterFlightLoopCallback(sample_plugin_loop, std::ptr::null_mut());

        let cmd_name = CString::new("sim/flight_controls/landing_gear_toggle").unwrap();
        let cmd = unsafe { XPLMFindCommand(cmd_name.as_ptr()) };
        assert!(!cmd.is_null());
        XPLMCommandOnce(cmd);
        let fired = take_pending_commands();
        assert!(fired.iter().any(|c| c == "sim/flight_controls/landing_gear_toggle"));
    }

    #[test]
    fn xplm_catalog_and_plugin_discovery() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        if !xp.is_dir() {
            return;
        }
        let cat = XplmCatalog::load_from_xplane(xp);
        assert!(
            cat.datarefs.len() > 2000,
            "expected > 2000 official X-Plane 10 DataRefs, got {}",
            cat.datarefs.len()
        );
        assert!(
            cat.commands.len() > 1000,
            "expected > 1000 official X-Plane 10 Commands, got {}",
            cat.commands.len()
        );
        let plugins = inspect_xpl_plugins(xp);
        assert!(!plugins.is_empty(), "expected at least one .xpl plugin in Resources/plugins");
    }

    #[test]
    fn xlua_script_dataref_discovery_zibo_style() {
        let zibo_dir = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10/Aircraft/Heavy Metal/B737-800X");
        if !zibo_dir.is_dir() {
            return;
        }
        let mut store = DataRefStore::new();
        let (drs, cmds) = discover_aircraft_xlua_scripts(zibo_dir, &mut store);
        assert!(drs > 100, "expected >100 Zibo 737-800X DataRefs, got {drs}");
        assert!(cmds > 100, "expected >100 Zibo 737-800X Commands, got {cmds}");
    }

    #[test]
    fn xlua_runtime_executes_dataref_logic_and_commands() {
        let mut store = DataRefStore::new();
        store.set("sim/cockpit/electrical/battery_on", 1.0);

        let mut rt = XluaRuntime::new();
        rt.load_script_str(
            "test_elec.lua",
            r#"
            simDR_bat = find_dataref("sim/cockpit/electrical/battery_on")
            b738_bus = create_dataref("laminar/B738/electric/dc_bus1", "number")
            b738_sw = create_dataref("laminar/B738/switches/taxi_light", "number")

            function flight_start()
                b738_sw = 0
            end

            function after_physics()
                if simDR_bat == 1 then
                    b738_bus = 28.0
                else
                    b738_bus = 0.0
                end
            end

            function toggle_taxi_CMDhandler(phase, duration)
                if phase == 0 then
                    if b738_sw == 0 then
                        b738_sw = 1
                    else
                        b738_sw = 0
                    end
                end
            end

            cmd_taxi = create_command("laminar/B738/toggle_switch/taxi_light", "Toggle Taxi", toggle_taxi_CMDhandler)
            "#,
            &mut store,
        );

        assert_eq!(rt.script_count(), 1);
        assert_eq!(rt.dataref_count(), 3);
        assert_eq!(rt.command_count(), 1);

        rt.tick(1.0 / 60.0, &mut store);
        assert!((store.get("laminar/B738/electric/dc_bus1") - 28.0).abs() < 1e-3);

        // Toggle switch via XLua command
        assert!(rt.invoke_command("laminar/B738/toggle_switch/taxi_light", &mut store));
        assert!((store.get("laminar/B738/switches/taxi_light") - 1.0).abs() < 1e-3);
        assert!(rt.invoke_command("laminar/B738/toggle_switch/taxi_light", &mut store));
        assert!((store.get("laminar/B738/switches/taxi_light") - 0.0).abs() < 1e-3);

        // Turn battery off -> bus drops to 0V
        store.set("sim/cockpit/electrical/battery_on", 0.0);
        rt.tick(1.0 / 60.0, &mut store);
        assert!((store.get("laminar/B738/electric/dc_bus1") - 0.0).abs() < 1e-3);
    }

    #[test]
    fn xlua_runtime_loads_real_zibo_scripts_safely() {
        let zibo_dir = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10/Aircraft/Heavy Metal/B737-800X");
        if !zibo_dir.is_dir() {
            return;
        }
        let mut store = DataRefStore::new();
        let mut rt = XluaRuntime::load_from_aircraft(zibo_dir, &mut store);
        assert!(
            rt.script_count() >= 10,
            "expected >=10 Zibo XLua scripts, got {}",
            rt.script_count()
        );
        assert!(
            rt.dataref_count() > 1000,
            "expected >1000 Zibo XLua DataRefs, got {}",
            rt.dataref_count()
        );
        assert!(
            rt.command_count() > 400,
            "expected >400 Zibo XLua Commands, got {}",
            rt.command_count()
        );
        // Must tick cleanly without panicking on real Zibo 737-800X Lua scripts
        rt.tick(1.0 / 60.0, &mut store);
        rt.tick(1.0 / 60.0, &mut store);
    }

    #[test]
    fn xplm3_arrays_commands_and_instancing_c_abi() {
        let mut store = DataRefStore::new();
        let arr_name = CString::new("sim/flightmodel/engine/ENGN_N1_").unwrap();
        let dr = unsafe { XPLMFindDataRef(arr_name.as_ptr()) };
        let vals = [88.5f32, 91.2, 89.0, 90.4];
        unsafe { XPLMSetDatavf(dr, vals.as_ptr(), 0, 4) };
        tick_xplm(1.0 / 60.0, &mut store);
        assert!((store.get("sim/flightmodel/engine/ENGN_N1_[1]") - 91.2).abs() < 1e-3);

        let mut out = [0.0f32; 4];
        let n = unsafe { XPLMGetDatavf(dr, out.as_mut_ptr(), 0, 4) };
        assert_eq!(n, 4);
        assert!((out[3] - 90.4).abs() < 1e-3);

        // XPLM 3.0 Instancing (used by xPilot / Swift / BetterPushback)
        let obj_path = CString::new("Resources/plugins/xPilot/CSL/B738.obj").unwrap();
        let obj = unsafe { XPLMLoadObject(obj_path.as_ptr()) };
        assert!(!obj.is_null());
        let inst = unsafe { XPLMCreateInstance(obj, std::ptr::null()) };
        assert!(!inst.is_null());
        let pose = XPLMDrawInfo {
            struct_size: std::mem::size_of::<XPLMDrawInfo>() as c_int,
            x: 120.0,
            y: 45.0,
            z: -300.0,
            pitch: 3.0,
            heading: 160.0,
            roll: -5.0,
        };
        unsafe { XPLMInstanceSetPosition(inst, &pose, std::ptr::null()) };
        let all = list_plugin_instances();
        assert!(all.iter().any(|i| (i.pos.x - 120.0).abs() < 1e-3 && i.obj_path.contains("B738.obj")));
        XPLMDestroyInstance(inst);
    }

    #[test]
    fn xplm_world_to_local_roundtrip() {
        set_xplm_world_origin(47.449, -122.309, 132.0);
        let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
        unsafe { XPLMWorldToLocal(47.459, -122.299, 632.0, &mut x, &mut y, &mut z) };
        assert!(x > 500.0 && z < -500.0 && (y - 500.0).abs() < 1e-3);
        let (mut lat, mut lon, mut alt) = (0.0, 0.0, 0.0);
        unsafe { XPLMLocalToWorld(x, y, z, &mut lat, &mut lon, &mut alt) };
        assert!((lat - 47.459).abs() < 1e-5 && (lon + 122.299).abs() < 1e-5 && (alt - 632.0).abs() < 1e-2);
    }

    #[test]
    fn xplm_custom_data_accessor_and_system_path() {
        set_xplm_system_path(Path::new("/tmp/X-Plane 10"));
        let mut buf = [0i8; 512];
        unsafe { XPLMGetSystemPath(buf.as_mut_ptr()) };
        let got = unsafe { CStr::from_ptr(buf.as_ptr()).to_str().unwrap() };
        assert_eq!(got, "/tmp/X-Plane 10/");

        static CUSTOM_VAL: AtomicI32 = AtomicI32::new(42);
        unsafe extern "C" fn get_custom(_rc: *mut c_void) -> f32 {
            CUSTOM_VAL.load(Ordering::SeqCst) as f32
        }
        unsafe extern "C" fn set_custom(_rc: *mut c_void, val: f32) {
            CUSTOM_VAL.store(val.round() as i32, Ordering::SeqCst);
        }
        let cname = CString::new("openxplane/test/custom_accessor").unwrap();
        let dr = unsafe {
            XPLMRegisterDataAccessor(
                cname.as_ptr(),
                2,
                1,
                std::ptr::null(),
                std::ptr::null(),
                Some(get_custom),
                Some(set_custom),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        assert!((XPLMGetDataf(dr) - 42.0).abs() < 1e-3);
        XPLMSetDataf(dr, 77.0);
        assert!((XPLMGetDataf(dr) - 77.0).abs() < 1e-3);
        XPLMUnregisterDataAccessor(dr);
    }

    #[test]
    fn xplm_command_handler_window_and_screen_size_c_abi() {
        set_xplm_screen_size(1920, 1080);
        let (mut w, mut h) = (0, 0);
        unsafe { XPLMGetScreenSize(&mut w, &mut h) };
        assert_eq!((w, h), (1920, 1080));

        static CMD_CALLS: AtomicI32 = AtomicI32::new(0);
        unsafe extern "C" fn on_cmd(_cmd: XPLMCommandRef, _phase: c_int, _rc: *mut c_void) -> c_int {
            CMD_CALLS.fetch_add(1, Ordering::SeqCst);
            1
        }
        let cname = CString::new("openxplane/test/cmd_handler").unwrap();
        let cmd = unsafe { XPLMCreateCommand(cname.as_ptr(), cname.as_ptr()) };
        XPLMRegisterCommandHandler(cmd, on_cmd, 1, std::ptr::null_mut());
        XPLMCommandOnce(cmd);
        assert!(CMD_CALLS.load(Ordering::SeqCst) >= 2);
        XPLMUnregisterCommandHandler(cmd, on_cmd, 1, std::ptr::null_mut());

        let params = XPLMCreateWindowT {
            struct_size: std::mem::size_of::<XPLMCreateWindowT>() as c_int,
            left: 100,
            top: 600,
            right: 500,
            bottom: 200,
            visible: 1,
            draw_window_func: std::ptr::null(),
            handle_mouse_click_func: std::ptr::null(),
            handle_key_func: std::ptr::null(),
            handle_cursor_func: std::ptr::null(),
            handle_mouse_wheel_func: std::ptr::null(),
            refcon: std::ptr::null_mut(),
        };
        let win = unsafe { XPLMCreateWindowEx(&params) };
        assert!(!win.is_null());
        XPLMSetWindowGeometry(win, 120, 620, 520, 220);
        let (mut l, mut t, mut r, mut b) = (0, 0, 0, 0);
        unsafe { XPLMGetWindowGeometry(win, &mut l, &mut t, &mut r, &mut b) };
        assert_eq!((l, t, r, b), (120, 620, 520, 220));
        XPLMSetWindowIsVisible(win, 0);
        XPLMDestroyWindow(win);
    }

    #[test]
    fn xplm_menus_and_navaid_lookup_c_abi() {
        let root = XPLMFindPluginsMenu();
        let mname = CString::new("BetterPushback").unwrap();
        let menu = unsafe { XPLMCreateMenu(mname.as_ptr(), root, 0, None, std::ptr::null_mut()) };
        assert!(!menu.is_null());
        let item = CString::new("Pre-plan Pushback").unwrap();
        let idx = unsafe { XPLMAppendMenuItem(menu, item.as_ptr(), std::ptr::null_mut(), 0) };
        assert_eq!(idx, 0);
        XPLMAppendMenuSeparator(menu);
        assert!(list_plugin_menus().iter().any(|m| m.name == "BetterPushback" && m.items.len() == 2));
        XPLMDestroyMenu(menu);

        set_xplm_navaids(vec![XplmNavEntry {
            nav_type: 4, // VOR
            lat: 47.435,
            lon: -122.309,
            elev_m: 112.0,
            freq_khz: 11680,
            ident: "SEA".to_string(),
            name: "SEATTLE VORTAC".to_string(),
        }]);
        let q = CString::new("SEA").unwrap();
        let nref = unsafe {
            XPLMFindNavAid(
                std::ptr::null(),
                q.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        assert_eq!(nref, 0);
        let (mut lat, mut lon, mut freq) = (0.0f32, 0.0f32, 0);
        let mut id_buf = [0i8; 32];
        unsafe {
            XPLMGetNavAidInfo(
                nref,
                std::ptr::null_mut(),
                &mut lat,
                &mut lon,
                std::ptr::null_mut(),
                &mut freq,
                std::ptr::null_mut(),
                id_buf.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
        }
        assert!((lat - 47.435).abs() < 1e-3 && freq == 11680);
        assert_eq!(unsafe { CStr::from_ptr(id_buf.as_ptr()).to_str().unwrap() }, "SEA");
    }

    #[test]
    fn xplm_terrain_probe_and_camera_position_c_abi() {
        set_xplm_terrain_elevation(12.5);
        let probe = XPLMCreateProbe(0);
        let mut info = XPLMProbeInfoT {
            struct_size: std::mem::size_of::<XPLMProbeInfoT>() as c_int,
            location_x: 0.0,
            location_y: 0.0,
            location_z: 0.0,
            normal_x: 0.0,
            normal_y: 0.0,
            normal_z: 0.0,
            velocity_x: 0.0,
            velocity_y: 0.0,
            velocity_z: 0.0,
            is_wet: 0,
        };
        let res = unsafe { XPLMProbeTerrainXYZ(probe, 45.0, 200.0, -80.0, &mut info) };
        assert_eq!(res, 0);
        assert!((info.location_y - 12.5).abs() < 1e-3 && (info.normal_y - 1.0).abs() < 1e-3);
        XPLMDestroyProbe(probe);

        set_xplm_camera_position(10.0, 25.0, -30.0, -5.0, 162.0, 2.0, 1.25);
        let mut cam = XPLMCameraPositionT {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            pitch: 0.0,
            heading: 0.0,
            roll: 0.0,
            zoom: 0.0,
        };
        unsafe { XPLMReadCameraPosition(&mut cam) };
        assert!((cam.y - 25.0).abs() < 1e-3 && (cam.heading - 162.0).abs() < 1e-3 && (cam.zoom - 1.25).abs() < 1e-3);
    }

    #[test]
    fn xplm_versions_elapsed_time_and_hotkeys_c_abi() {
        let (mut xp_v, mut xplm_v, mut host) = (0, 0, 0);
        unsafe { XPLMGetVersions(&mut xp_v, &mut xplm_v, &mut host) };
        assert!(xp_v >= 10_000 && xplm_v >= 200 && host == 1);
        assert!(XPLMGetElapsedTime() >= 0.0);
        let desc = CString::new("Toggle Overlay").unwrap();
        let hk = unsafe { XPLMRegisterHotKey(b'K' as c_char, 1, desc.as_ptr(), None, std::ptr::null_mut()) };
        assert!(!hk.is_null());
        assert!(XPLMCountHotKeys() >= 1);
        XPLMUnregisterHotKey(hk);
    }

    #[test]
    fn xplm_planes_and_speak_string_c_abi() {
        let msg = CString::new("Cleared for takeoff runway 16L").unwrap();
        unsafe { XPLMSpeakString(msg.as_ptr()) };
        let spoken = drain_spoken_strings();
        assert!(spoken.iter().any(|s| s.contains("16L")));

        let path = CString::new("Aircraft/Heavy Metal/B737-800X/b738.acf").unwrap();
        unsafe { XPLMSetAircraftModel(1, path.as_ptr()) };
        let (mut total, mut active, mut ctrl) = (0, 0, -1);
        unsafe { XPLMCountAircraft(&mut total, &mut active, &mut ctrl) };
        assert!(total >= 2 && active >= 2 && ctrl == 0);
        let mut fbuf = [0i8; 256];
        let mut pbuf = [0i8; 512];
        unsafe { XPLMGetNthAircraftModel(1, fbuf.as_mut_ptr(), pbuf.as_mut_ptr()) };
        assert_eq!(unsafe { CStr::from_ptr(fbuf.as_ptr()).to_str().unwrap() }, "b738.acf");
    }

    #[test]
    fn xplm_plugin_manager_c_abi() {
        let mut name = [0i8; 256];
        let mut sig = [0i8; 256];
        unsafe {
            XPLMGetPluginInfo(1, name.as_mut_ptr(), std::ptr::null_mut(), sig.as_mut_ptr(), std::ptr::null_mut());
        }
        assert_eq!(unsafe { CStr::from_ptr(sig.as_ptr()).to_str().unwrap() }, "org.openxplane.xplm");
        assert_eq!(XPLMIsPluginEnabled(1), 1);
        XPLMDisablePlugin(1);
        assert_eq!(XPLMIsPluginEnabled(1), 0);
        assert_eq!(XPLMEnablePlugin(1), 1);
        assert_eq!(XPLMIsPluginEnabled(1), 1);
        XPLMReloadPlugins();
    }

    #[test]
    fn xplm_create_flight_loop_and_prefs_path_c_abi() {
        set_xplm_system_path(Path::new("/tmp/X-Plane 10"));
        let mut pbuf = [0i8; 512];
        unsafe { XPLMGetPrefsPath(pbuf.as_mut_ptr()) };
        let prefs = unsafe { CStr::from_ptr(pbuf.as_ptr()).to_str().unwrap() };
        assert!(prefs.ends_with("Output/preferences/X-Plane.prf"));
        assert_eq!(unsafe { CStr::from_ptr(XPLMGetDirectorySeparator()).to_str().unwrap() }, "/");

        static FL_HITS: AtomicI32 = AtomicI32::new(0);
        extern "C" fn on_fl(_e1: f32, _e2: f32, _c: c_int, _rc: *mut c_void) -> f32 {
            FL_HITS.fetch_add(1, Ordering::SeqCst);
            -1.0
        }
        let params = XPLMCreateFlightLoopT {
            struct_size: std::mem::size_of::<XPLMCreateFlightLoopT>() as c_int,
            phase: 0,
            callback_func: on_fl,
            refcon: std::ptr::null_mut(),
        };
        let fl_id = unsafe { XPLMCreateFlightLoop(&params) };
        assert!(!fl_id.is_null());
        XPLMScheduleFlightLoop(fl_id, -1.0, 1);
        let mut dr = DataRefStore::new();
        tick_xplm(0.016, &mut dr);
        assert!(FL_HITS.load(Ordering::SeqCst) >= 1);
        XPLMDestroyFlightLoop(fl_id);
    }

    #[test]
    fn xplm_messaging_key_sniffer_and_fms_c_abi() {
        let before = plugin_messages_count();
        XPLMSendMessageToPlugin(-1, 108, std::ptr::null_mut());
        assert_eq!(plugin_messages_count(), before + 1);
        assert_eq!(XPLMRegisterKeySniffer(std::ptr::null(), 1, std::ptr::null_mut()), 1);
        assert_eq!(XPLMUnregisterKeySniffer(std::ptr::null(), 1, std::ptr::null_mut()), 1);
        assert_eq!(XPLMGetLanguage(), 1);
        assert!(XPLMCountFMSEntries() >= 1 && XPLMGetDestinationFMSEntry() >= 0);
    }

    #[test]
    fn xplm_map_layer_and_fms_entry_rw_c_abi() {
        let map_id = CString::new("XPLM_MAP_USER_INTERFACE").unwrap();
        assert_eq!(unsafe { XPLMMapExists(map_id.as_ptr()) }, 1);
        let layer = XPLMCreateMapLayer(std::ptr::null());
        assert!(!layer.is_null());
        assert_eq!(XPLMDestroyMapLayer(layer), 1);

        let (mut mx, mut my) = (0.0f32, 0.0f32);
        let (mut lat, mut lon) = (0.0f64, 0.0f64);
        unsafe {
            XPLMMapProject(std::ptr::null_mut(), 47.55, -122.20, &mut mx, &mut my);
            XPLMMapUnproject(std::ptr::null_mut(), mx, my, &mut lat, &mut lon);
        }
        assert!((lat - 47.55).abs() < 1e-3 && (lon - (-122.20)).abs() < 1e-3);

        XPLMSetFMSEntryLatLon(4, 48.12, -122.45, 14000);
        let (mut ty, mut nref, mut alt) = (0, 0, 0);
        let (mut flt, mut fln) = (0.0f32, 0.0f32);
        let mut id_buf = [0 as c_char; 32];
        unsafe {
            XPLMGetFMSEntryInfo(4, &mut ty, id_buf.as_mut_ptr(), &mut nref, &mut alt, &mut flt, &mut fln);
        }
        assert_eq!(alt, 14000);
        assert!((flt - 48.12).abs() < 0.01 && (fln - (-122.45)).abs() < 0.01);
        XPLMClearFMSEntry(4);
    }

    #[test]
    fn xp_widgets_core_c_abi_lifecycle() {
        let title = CString::new("BetterPushback Planner").unwrap();
        let w = unsafe {
            XPCreateWidget(100, 400, 500, 100, 1, title.as_ptr(), 1, std::ptr::null_mut(), 1)
        };
        assert!(!w.is_null());
        assert_eq!(XPIsWidgetVisible(w), 1);
        XPHideWidget(w);
        assert_eq!(XPIsWidgetVisible(w), 0);
        XPShowWidget(w);
        assert_eq!(XPIsWidgetVisible(w), 1);

        let updated = CString::new("Pushback Ready").unwrap();
        let mut buf = [0 as c_char; 64];
        unsafe {
            XPSetWidgetDescriptor(w, updated.as_ptr());
            let len = XPGetWidgetDescriptor(w, buf.as_mut_ptr(), 64);
            assert_eq!(len, 14);
            assert_eq!(CStr::from_ptr(buf.as_ptr()).to_str().unwrap(), "Pushback Ready");
        }
        XPSetWidgetProperty(w, 1101, 42);
        let mut exists = 0;
        let val = unsafe { XPGetWidgetProperty(w, 1101, &mut exists) };
        assert_eq!(exists, 1);
        assert_eq!(val, 42);
        XPDestroyWidget(w, 1);
        assert_eq!(XPIsWidgetVisible(w), 0);
    }
}
