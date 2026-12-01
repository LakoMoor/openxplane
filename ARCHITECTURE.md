# OpenXPlane Architecture

OpenXPlane is a clean-room, 64-bit multi-crate **Rust** reimplementation of the **X-Plane 10** flight simulator engine (modeled on [openOMSI](https://github.com/openOMSI-org/openOMSI) and OpenMW). It runs natively on an unmodified X-Plane 10 installation without shipping any proprietary assets.

## Workspace Crate Map (10 Crates)

```text
openxplane/
├── crates/
│   ├── xpl-formats/    # Zero-GPU parsers: .afl, .acf, OBJ8 (ANIM_*, ATTR_manip_*), apt.dat, 7z .dsf (DEM/OBJT/POLY/NET), library.txt, .fac/.for, earth_nav/fix/awy.dat
│   ├── xpl-config/     # openxplane.toml pilot profiles, scenery_packs.ini catalog, per-aircraft liveries/
│   ├── xpl-dataref/    # Typed X-Plane DataRef bus (sim/flightmodel2/*, sim/cockpit2/*)
│   ├── xpl-world/      # ISA atmosphere, WGS84<->ENU projection, multi-tile 1°×1° DSF terrain cache
│   ├── xpl-fdm/        # 6-DOF Blade-Element FDM (Piston/Turboprop/Jet/Helicopter), ILS LOC+GS, Systems, Ground Effect, Replay
│   ├── xpl-net/        # Native UDP multiplayer (OXPL v1 binary protocol)
│   ├── xpl-audio/      # rodio WAV engine/propeller audio loop synthesizer
│   ├── xpl-xplm/       # XPLM 2.10 C-ABI layer (DataRefs, Commands, FlightLoops, DataRefs.txt/Commands.txt catalog, dlopen .xpl loader)
│   ├── xpl-render/     # wgpu Metal/Vulkan 3D renderer, DDS/PNG + *_LIT emissive shader, Dynamic Panel.png (Six-Pack + GNS 430), PNG/GIF export
│   └── xpl-app/        # winit + egui desktop simulator, openOMSI-style Launcher, X-Plane 10 menus, Local Map, Radio/ATC, Failures, Replay
└── docs/               # GitHub Pages website & live GPU screenshots/GIFs
```

## Runtime Data Flow

1. **Asset Loading (`xpl-formats`, `xpl-config`)**:
   - Reads `openxplane.toml`, `scenery_packs.ini`, and indexes `library.txt` (~15,905 virtual paths) plus `Resources/plugins/DataRefs.txt` (4,095 DataRefs) & `Commands.txt` (1,307 Commands).
   - Parses `.acf` aircraft, `.afl` airfoils, OBJ8 meshes (with Latin-1/CR normalization & DDS textures), `apt.dat` runways/taxiways, and 7z-compressed `.dsf` terrain/overlay tiles.
2. **Simulation Loop (`xpl-world`, `xpl-fdm`, `xpl-dataref`, `xpl-xplm`)**:
   - Multi-tile `RunwayScene` streams adjacent 1°×1° DSF tiles on demand and supplies smooth runway-flattened ground elevation.
   - `BladeElementFdm` integrates 6-DOF rigid-body dynamics at 240 Hz (4 substeps/frame) with `.afl` polars, ground effect, multi-engine Jet/Turboprop/Piston/Helicopter propulsion, electrical/APU/hydraulic systems, coupled ILS LOC+GS autopilot, and 60-second Replay recording.
   - Publishes all states to `DataRefStore` and ticks `xpl-xplm` plugin callbacks.
3. **GPU Rendering & UI (`xpl-render`, `xpl-app`)**:
   - `SceneRenderer` (`wgpu 22.1`) renders tiled `.dds` DSF terrain, textured `rway_pave.dds` runways, DSF `NET` roads, textured 3D city skyscrapers & `.fac` buildings (with `*_LIT` night windows), 4,500+ `.for` trees, volumetric `cloud_puff0.png` clouds, animated OBJ8 aircraft, 3D runway/PAPI lighting, and live dynamic `Panel.png` gauges + GNS 430 GPS.
