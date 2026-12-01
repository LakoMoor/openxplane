# Contributing to OpenXPlane

Thank you for your interest in **OpenXPlane**! Like [openOMSI](https://github.com/openOMSI-org/openOMSI) and OpenMW, OpenXPlane is a **strictly clean-room, open-source Rust reimplementation** of the X-Plane 10 engine.

## Clean-Room Policy
- **Never commit copyrighted X-Plane 10 assets** (`.acf`, `.afl`, `.obj`, `.dsf`, `.png`, `.wav`, or binaries).
- All format parsers (`xpl-formats`) must be implemented from publicly documented X-Plane specifications (OBJ8, ACF, AFL, apt.dat, DSF, nav.dat, XPLM SDK).
- Real-asset tests in `xpl-formats` and `xpl-fdm` gracefully skip when local X-Plane 10 files are absent (so CI passes cleanly without proprietary assets).

## Workspace Layout
- `crates/xpl-formats` — Zero-GPU parsers (`.afl`, `.acf`, `.obj` + `ATTR_manip_*`, `apt.dat`, 7z `.dsf`, `earth_nav.dat`).
- `crates/xpl-config` — `openxplane.toml` profiles, `scenery_packs.ini`, and aircraft `liveries/`.
- `crates/xpl-net` — Native UDP multiplayer (`OXPL` v1).
- `crates/xpl-dataref` — X-Plane DataRef bus.
- `crates/xpl-world` — ISA atmosphere, WGS84<->ENU projection, DSF terrain heightfield.
- `crates/xpl-fdm` — 6-DOF Blade-Element flight dynamics, autopilot, weather, fuel.
- `crates/xpl-audio` — `rodio` WAV engine/prop audio.
- `crates/xpl-xplm` — XPLM 2.10 C-ABI plugin layer.
- `crates/xpl-render` — `wgpu` 3D renderer, live dynamic 3D cockpit panel, GIF/PNG export.
- `crates/xpl-app` — Launcher + desktop simulator (`winit` + `egui`).

## Running Tests & Capturing Media
```bash
cargo test --workspace
cargo run --release -p xpl-app -- --xplane-dir "/path/to/X-Plane 10"
```
