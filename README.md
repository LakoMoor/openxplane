# OpenXPlane

An open-source, clean-room **Rust** reimplementation of the **X-Plane 10** flight simulator engine (inspired by [openOMSI](https://github.com/openOMSI-org/openOMSI) and OpenMW). Point OpenXPlane at your existing X-Plane 10 installation to fly unmodified `.acf` aircraft (Piston, Turboprop, Heavy Metal Jets, and Helicopters), `.afl` airfoils, interactive 3D `*_cockpit.obj` cockpits, `apt.dat` airports, and 7z-compressed `.dsf` terrain & scenery on a modern 64-bit `wgpu` engine.

> **Note:** OpenXPlane contains **no** proprietary X-Plane 10 assets. You must supply your own installed copy of X-Plane 10.

## Live Captures (Rendered Directly on Metal `wgpu`)

| Cessna 172SP over Textured Seattle / KSEA City | Boeing 747-400 Night Departure (`*_LIT` Windows) |
| :---: | :---: |
| ![KSEA City Flyover](docs/assets/screenshots/ksea_city_flyover.png) | ![B747 Night LIT](docs/assets/screenshots/b747_night_lit.png) |

| Interactive 3D Cockpit (1:1 Switches & GNS 430) | 6-DOF Blade-Element Takeoff & DSF Terrain |
| :---: | :---: |
| ![3D Cockpit Controls GIF](docs/assets/screenshots/cockpit_switches.gif) | ![KSEA Takeoff GIF](docs/assets/screenshots/takeoff_climb.gif) |

| Bell 206 JetRanger Helicopter Hover | Night Final Approach & Live 3° PAPI |
| :---: | :---: |
| ![Bell 206 Hover](docs/assets/screenshots/bell206_ksea_hover.png) | ![KSEA Night Approach](docs/assets/screenshots/ksea_night_approach.png) |

## Feature Parity Matrix (24/24 Passing Workspace Tests)

| Subsystem | Status | Implementation Highlights |
|---|---|---|
| **Launcher & Mod Profiles** (`xpl-config`) | Done | openOMSI-style Launcher, `openxplane.toml` profiles, `scenery_packs.ini`, recursive `Aircraft/` & `liveries/` discovery |
| **X-Plane 10 Formats** (`xpl-formats`) | Done | `.afl` v900, `.acf` v1004, OBJ8 (`ANIM_*`, `ATTR_manip_*`, `.dds`), `apt.dat` v1050, 7z `.dsf` (DEM + `OBJT` + `POLY` + `NET`), `library.txt` (15,905 assets), `.fac`/`.for`, `earth_nav/fix/awy.dat` |
| **6-DOF Flight Dynamics** (`xpl-fdm`) | Done | Blade-Element `.afl` polars, Piston / Turboprop / 4-Engine Jet (`B747-400`) / Helicopter (`Bell 206`), Retractable Gear, Speedbrakes, Ground Effect, Electrical/APU/Hydraulics, Failures, 60s Replay |
| **Interactive 3D Cockpit** (`xpl-render`) | Done | Raycasted `ATTR_manip_*` switches/levers/yokes + live dynamic `Panel.png` Six-Pack, Garmin GNS 430 GPS & red LED radio stack |
| **3D World & Night Lighting** (`xpl-world`, `xpl-render`) | Done | Multi-tile 1°×1° DSF streaming, `.dds` terrain & `rway_pave.dds` runways, DSF `NET` roads, 650+ textured city buildings (`*_LIT`), 4,500+ `.for` trees, volumetric `cloud_puff0.png` clouds, runway/approach/PAPI lights |
| **IFR, ATC & X-Plane UI** (`xpl-app`) | Done | Local Map (`M`), Coupled ILS LOC+GS Autoland, Radio Stack & ATC, Weight & Balance, Equipment Failures, Flight Replay (`P`), Airfoil Polar Inspector |
| **Multiplayer, Audio & XPLM** (`xpl-net`, `xpl-audio`, `xpl-xplm`) | Done | Native `OXPL` v1 UDP multiplayer, `rodio` WAV engine audio, XPLM 2.10 C-ABI (`DataRefs.txt` 4,095 + `Commands.txt` 1,307 + POSIX `dlopen` `.xpl` loader) |

See [ARCHITECTURE.md](ARCHITECTURE.md) for the full 10-crate design and runtime data flow.

## Quickstart
```bash
# Run all 24 workspace tests
cargo test --workspace

# Launch OpenXPlane (opens Launcher UI)
cargo run --release -p xpl-app -- --xplane-dir "/path/to/X-Plane 10"

# Skip Launcher and jump straight onto KSEA runway
cargo run --release -p xpl-app -- --xplane-dir "/path/to/X-Plane 10" --airport KSEA --quick-start
```

## Controls
- **3D Cockpit Mouse**: Left-click switches (`ATTR_manip_toggle`), left-drag throttle/mixture/flaps/trim/yoke, right-drag to look around.
- `W`/`S` or `Up`/`Down` — Pitch · `A`/`D` or `Left`/`Right` — Roll · `Q`/`E` — Rudder/steering
- `Shift`/`Ctrl` (or `=`/`-`) — Throttle / Collective · `B` brakes · `G` landing gear · `1`/`2`/`F` flaps · `3`/`4` speedbrakes
- `M` Local Map · `P` Flight Replay · `V` 3D force vectors · `O` cabin doors · `U` mute audio · `C` camera · `R` reset
