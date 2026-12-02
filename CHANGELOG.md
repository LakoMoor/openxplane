# Changelog

All notable changes to **OpenXPlane** are documented in this file.

## [0.3.0] - 2026-12-02

### Added
- **Supersonic Fighters (`FA-22A Raptor`)**: Afterburner propulsion (+48% thrust & ram recovery above 90% throttle), transonic wave drag bump (`Mach 0.92..1.10`), 5th-gen Fly-By-Wire (FBW) stability augmentation, twin 3D afterburner plumes, green Military Fighter HUD (`MACH`, `G`, `AB`, pitch ladder), and `fa22_raptor_supersonic_afterburner` unit test + `fa22_supersonic_afterburner.png` GPU capture.
- **Weather & Atmosphere 2.0**: Live `precipitation`, `turbulence`, and `visibility_m` sliders in Weather panel, 3-axis turbulence gusts & rotational buffet in `BladeElementFdm`, dynamic exponential fog density (`fog_color.w`) in `shader.wgsl`, and 3D camera-relative rain/snow streaks.
- **Full 3D Airport (`apt.dat 1300` Gates + Blue Taxiway Edge Lights)**: Parsed `1300` & legacy `15` airport gates in `xpl-formats`, extruded 3D terminal jetways in `xpl-render`, added `Location -> Spawn at Gate` selector in `xpl-app`, and rendered blue taxiway edge lights along `apt.dat 110` taxiway perimeters at dusk/night.
- **CI Rust 1.100 Compatibility**: Added `-A clippy::chunks_exact_to_as_chunks` to `.github/workflows/ci.yml` so Linux CI stays green on newer Clippy releases.

## [0.2.0] - 2026-12-02

### Added
- **2048×2048 Directional Sun Shadow Mapping (3×3 PCF)** in `xpl-render` (`shadow_pipeline` + `vs_shadow`) casting real-time aircraft and scenery shadows onto runways, taxiways, and terrain, plus animated wave normal ripples on Puget Sound water.
- **Multi-Aircraft 3D Glass Cockpit (`PanelStyle::GlassAirliner`)**: automatic Boeing 747-400 live PFD (horizon + IAS/ALT tapes), ND (compass rose + FMS course), and 4-engine N1% EICAS displays (`b747_cockpit_glass.png`).
- **FMS/GPS Route Planner & Live 3D AI Traffic (`xpl-fdm/src/fms.rs`)**: waypoint sequencing (`FmsRoute`) with magenta route display on Local Map (`M`) and 6 live AI aircraft (`UAL412`, `ASA108`, `DAL291`, `SWA744`, `N518SP`, `FDX88`) rendered in 3D space and on the Local Map.
- **Rendering Options & Mouse-Yoke Crosshair Box** (`Settings -> Rendering Options`) in `xpl-app`.
- **Cross-Platform GitHub Releases Workflow** (`.github/workflows/release.yml`) building macOS (`arm64`), Linux (`x86_64`), and Windows (`x86_64`) archives on `v*` tags.

## [0.1.0] - 2026-12-02

### Added
- **10-Crate Modular Rust Architecture** (`xpl-formats`, `xpl-config`, `xpl-dataref`, `xpl-world`, `xpl-fdm`, `xpl-net`, `xpl-audio`, `xpl-xplm`, `xpl-render`, `xpl-app`).
- **Native X-Plane 10 Format Parsers**: `.afl` v900, `.acf` v1004 (Piston, Turboprop, Jet, Helicopter), OBJ8 (`ANIM_*`, `ATTR_manip_*`, `.dds`, Latin-1/CR safe), `apt.dat` v1050 runways & `110` taxiways, 7z `.dsf` DEM + `OBJT` + `POLY` + `NET`, `library.txt` (15,905 virtual assets), `.fac`/`.for`, `earth_nav.dat`, `earth_fix.dat`, `earth_awy.dat`.
- **6-DOF Blade-Element FDM**: Real `.afl` polars, multi-engine Jet (`Boeing 747-400 United`), Helicopter (`Bell 206 JetRanger`), Piston (`Cessna 172SP`), retractable gear, speedbrakes, ground effect, electrical/APU/starter/hydraulic systems, coupled ILS LOC+GS autoland, failures, and 60s Flight Replay.
- **Interactive 3D Cockpit & World Renderer (`wgpu`)**: Raycasted `ATTR_manip_*` switches/levers/yokes, dynamic `Panel.png` with calibrated Six-Pack & Garmin GNS 430, `.dds` terrain & runway textures, `*_LIT` emissive night shader, 3D city & highways, 4,500 `.for` trees, volumetric `cloud_puff0.png` clouds, runway/PAPI night lighting, and headless PNG/GIF export.
- **openOMSI-Style Launcher, Multiplayer & XPLM 2.10**: `openxplane.toml` profiles, `scenery_packs.ini`, per-aircraft `liveries/`, `OXPL` v1 UDP multiplayer, `rodio` WAV audio, `DataRefs.txt` (4,095) & `Commands.txt` (1,307) catalog, and POSIX `dlopen` `.xpl` plugin loader.
- **CI & GitHub Pages**: Automated Linux `clippy` (`-D warnings`) + `cargo test --workspace` (24/24 tests) and live showcase at https://lakomoor.github.io/openxplane/.
