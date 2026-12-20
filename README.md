<div align="center">

# ✈️ OpenXPlane

**A clean-room, open-source 64-bit Rust reimplementation of the X-Plane 10 flight simulator engine.**

[![CI & Pages](https://github.com/LakoMoor/openxplane/actions/workflows/ci.yml/badge.svg)](https://github.com/LakoMoor/openxplane/actions/workflows/ci.yml)
[![Website](https://img.shields.io/badge/Live%20Site-lakomoor.github.io%2Fopenxplane-0ea5e9?logo=githubpages&logoColor=white)](https://lakomoor.github.io/openxplane/)
[![Rust](https://img.shields.io/badge/Rust-2021%20Edition-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Graphics](https://img.shields.io/badge/Renderer-wgpu%20(Metal%20%7C%20Vulkan%20%7C%20DX12)-6366f1)](https://wgpu.rs/)
[![Tests](https://img.shields.io/badge/Workspace%20Tests-181%20Passing-22c55e)](#testing--verification)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

[**Live Website & Gallery**](https://lakomoor.github.io/openxplane/) · [**Architecture**](ARCHITECTURE.md) · [**Quickstart**](#-quickstart) · [**Contributing**](CONTRIBUTING.md)

<br />

![OpenXPlane Boeing 747-400 Night Departure at KSEA](docs/assets/screenshots/b747_night_lit.png)

*Boeing 747-400 United departing KSEA at night — 18 native OBJ8 parts, `.dds` textures, emissive `*_LIT` cabin windows & tail logo, textured runways, and illuminated airport lighting rendered directly on Metal `wgpu`.*

</div>

---

## ✨ What is OpenXPlane?

Inspired by [**openOMSI**](https://github.com/openOMSI-org/openOMSI) and [**OpenMW**](https://openmw.org/), **OpenXPlane** is a modular, clean-room Rust reimplementation of the **X-Plane 10** runtime. Point OpenXPlane at your existing, unmodified X-Plane 10 installation to fly stock and custom `.acf` aircraft (Piston, Turboprop, Heavy Metal Jets, and Helicopters), `.afl` airfoils, interactive 3D `*_cockpit.obj` cockpits, `apt.dat` airports, and 7z-compressed `.dsf` terrain & scenery on a modern 64-bit `wgpu` engine.

> **Legal Notice:** OpenXPlane is a strictly clean-room implementation and contains **no** proprietary X-Plane 10 assets, code, or binaries. You must supply your own legal copy of X-Plane 10.

---

## 📸 Live GPU Captures (Metal `wgpu`)

All screenshots and animated GIFs below are captured directly from OpenXPlane's headless Metal `wgpu` renderer using unmodified X-Plane 10 assets.

| King Air C90B — 12 Live Turboprop Dials, Dual GNS 530/430 & EHSI (`v12.0.0`) | Live `Open Livery` Swap & 4-Mode `Local Map` (GIF, `v12.0.0`) |
| :---: | :---: |
| ![King Air C90B 1:1 Turboprop Cockpit](docs/assets/screenshots/gfx_v120_king_air_c90b_turboprop_gauges_1to1.png) | ![Live Livery Swap & 4-Mode Local Map GIF](docs/assets/screenshots/ui_v120_live_livery_swap_and_local_map.gif) |
| *64 live animated gauges: Dual ITT/Torque/Prop/N1/FF/Oil, Dual GNS 530+430, clean EHSI & `N43XS`* | *24-frame Metal GPU capture: hot-swapping 4 C172 liveries + cycling all 4 `Local Map` chart modes* |

| Zibo 737-800X — Live `KLM PH-BXW` Livery Hot-Swap (`v12.0.0`) | 1:1 `Aircraft → Open Livery` — C172 `skyhawk waves` (`v12.0.0`) |
| :---: | :---: |
| ![Zibo 737-800X KLM Livery Swap](docs/assets/screenshots/gfx_v120_b738_klm_livery_live_swap.png) | ![1:1 XP10 Open Livery Cessna 172SP](docs/assets/screenshots/ui_v120_xp10_open_livery_c172_skyhawk_waves.png) |
| *Universal `liveries/<name>/objects/` `.dds`/`.png` override on 75-part 4K Boeing 737-800X* | *Classic X-Plane 10 `Open Livery` dialog repainting Cessna 172SP live on Metal GPU* |

| 1:1 Interactive 4-Mode `Location → Local Map` (`v12.0.0`) | 1:1 Cessna 172SP Radio Stack — 3x Garmin 430, XPDR & KAP 140 (`v11.8.0`) |
| :---: | :---: |
| ![1:1 Interactive Local Map](docs/assets/screenshots/ui_v120_xp10_interactive_local_map_1to1.png) | ![1:1 Cessna 172SP Full Radio Stack XPDR AP](docs/assets/screenshots/gfx_v118_c172_full_radio_stack_xpdr_ap_1to1.png) |
| *`Textured / Sectional / Low / High Enroute`, click-drag teleport, live `Alt/Spd/Hdg/Pit` & 1-click NAV tune* | *Hi-res 3× Garmin GNS 430 (Unit 1 synced), glowing amber `ALT 1200` XPDR & `3500 / 185` KAP 140 Autopilot* |

| P.180 Avanti II Glass Flight Deck & `Ctrl+M` Vectors (GIF, `v11.8.0`) | P.180 Avanti II — Full Live Glass PFD, EHSI & MFD Map (`v11.8.0`) |
| :---: | :---: |
| ![P.180 Glass Cockpit & Ctrl+M Flight Model Vectors GIF](docs/assets/screenshots/ui_v118_p180_glass_and_flight_model_vectors_live.gif) | ![P.180 Avanti II Full Glass PFD MFD](docs/assets/screenshots/gfx_v118_p180_avanti_full_glass_pfd_mfd_1to1.png) |
| *24-frame Metal GPU capture: P.180 Avanti II live PFD/EHSI/MFD + Cessna 172SP `Ctrl+M` 3D blade-element vectors* | *Zero hardcoding: `horizon_glass_BC`, `HSI_glass_BC`, live `map_s_BC` MFD, dual `ASI_preset_BC` & `VVI_6000_BC`* |

| Schleicher ASK-21 — Live `ASI_adap_GA`, Vario & Alt (`v11.8.0`) | 1:1 Cessna 172SP Gauges — `P acf/_cus_rnd_*` & Multi-Col `-2.png` (`v11.6.0`) |
| :---: | :---: |
| ![ASK-21 Glider Full 1:1 Instruments](docs/assets/screenshots/gfx_v118_ask21_full_instruments_1to1.png) | ![1:1 Cessna 172SP Gauges Closeup](docs/assets/screenshots/gfx_v116_c172_gauges_1to1_closeup.png) |
| *Universal `*_nodig` resolver brings ASK-21 `ASI_adap_GA` airspeed alive alongside clean variometer & altimeter* | *1:1 Davtron OAT/Clock, Twin Fuel, EGT/FF, Oil T/P, Vac/Amp, Turn Coord (`turn-2.png` + `turn.txt`) & Standard Six* |

| Live Banking 1:1 Gauges: C172 & F-4 Phantom II (GIF, `v11.6.0`) | F-4 Phantom II — Crystal-Clean Mechanical HSI (`v11.6.0`) |
| :---: | :---: |
| ![1:1 Live Banking Gauges GIF](docs/assets/screenshots/ui_v116_c172_and_f4_gauges_live_bank.gif) | ![F-4 Phantom II Crystal-Clean HSI](docs/assets/screenshots/gfx_v116_f4_phantom_crystal_clean_hsi.png) |
| *24-frame Metal GPU capture: live banking Turn Coordinator, Horizon, ASI, Altimeter, DG & clean F-4 HSI* | *6-column `HSI-2.png` slicer + universal `-4.png` digit-atlas guard — zero `0123456789` bleed* |

| Schleicher ASK-21 — Clean `vvi_adap` Variometer (`v11.6.0`) | Space Shuttle Orbiter — 3D MEDS Cockpit (`v11.4.0`) |
| :---: | :---: |
| ![ASK-21 Glider Clean Variometer](docs/assets/screenshots/gfx_v116_ask21_clean_vario_cockpit.png) | ![Space Shuttle Orbiter 3D Cockpit](docs/assets/screenshots/gfx_v114_space_shuttle_3d_cockpit.png) |
| *Universal `-4.png` font guard & 3-col `VVI-2.png` slicer on `ASK21_cockpit_INN.obj`* | *Zero hardcoding: `Orbiter_Cockpit.obj` MEDS flight deck, overhead RCS panels & HUD* |

| P.180 Avanti II Ferrari 3D Cockpit (GIF, `v11.4.0`) | 1:1 X-Plane 10 `Aircraft & Situations` (`v11.4.0`) |
| :---: | :---: |
| ![P.180 Avanti II Live 3D Cockpit GIF](docs/assets/screenshots/ui_v114_p180_avanti_cockpit_live_flight.gif) | ![1:1 XP10 Aircraft & Situations](docs/assets/screenshots/ui_v114_xp10_aircraft_situations_1to1.png) |
| *24-frame Piaggio P.180 Avanti II Ferrari Team `avanti_COCKPIT_INN.obj` banking flight* | *All 9 iconic X-Plane 10 `Special Starts` + `Other Aircraft (AI)` + `Saved Situations`* |

| 1:1 X-Plane 10 `Date & Time` Golden Hour Sunset (`v11.2.0`) | 1:1 `Date & Time` Day → Sunset → Night LIT (GIF, `v11.2.0`) |
| :---: | :---: |
| ![1:1 XP10 Date & Time Golden Hour](docs/assets/screenshots/ui_v112_xp10_date_time_golden_hour_1to1.png) | ![1:1 XP10 Day to Night Date & Time GIF](docs/assets/screenshots/ui_v112_xp10_day_to_night_datetime_live.gif) |
| *`Jul 15 · Local 18:45 · GMT 02:45Z` lighting up B747-400 `*_LIT` cabin & tail logo at sunset* | *24-frame live `Date & Time` sweep (`07:00 → 18:45 → 22:30`) illuminating B747-400 `*_LIT`!* |

| Real World `apt.dat` Search + `3/10 nm Final` (`v11.2.0`) | 1:1 X-Plane 10 5-Channel `Sound Settings` Mixer (`v11.2.0`) |
| :---: | :---: |
| ![1:1 XP10 World apt.dat Search](docs/assets/screenshots/ui_v112_xp10_world_apt_dat_search_1to1.png) | ![1:1 XP10 Sound Mixer](docs/assets/screenshots/ui_v112_xp10_sound_mixer_1to1.png) |
| *Live search across 30,000+ real `apt.dat` airports, real runways & 3° ILS glideslope spawn* | *Independent `Master / Engine / Avionics / Wind / ATC` gains + `Verbal & Text ATC`* |

| 1:1 X-Plane 10 `Select Global Airport` (`v11.0.0`) | 1:1 X-Plane 10 Menu Dialogs Live Flow (GIF, `v11.0.0`) |
| :---: | :---: |
| ![1:1 XP10 Select Global Airport](docs/assets/screenshots/ui_v110_xp10_select_global_airport_1to1.png) | ![1:1 XP10 Airport Aircraft Joystick GIF](docs/assets/screenshots/ui_v110_xp10_airport_aircraft_joystick_live.gif) |
| *`apt.dat` ICAO search, `RWY 16L..34R`, `Ramp Start`, `3 nm / 10 nm Final` & `Go to this Airport`* | *24-frame flow: `Select Global Airport` → `Open Aircraft` → 5-Tab `Joystick & Equipment`* |

| 1:1 X-Plane 10 `Open Aircraft (.acf Browser)` (`v11.0.0`) | 1:1 X-Plane 10 5-Tab `Joystick & Equipment` (`v11.0.0`) |
| :---: | :---: |
| ![1:1 XP10 Open Aircraft Browser](docs/assets/screenshots/ui_v110_xp10_open_aircraft_browser_1to1.png) | ![1:1 XP10 Joystick 5-Tabs](docs/assets/screenshots/ui_v110_xp10_joystick_5tabs_1to1.png) |
| *Category tabs (`GA / Heavy / Fighters / Helis / Gliders`) browsing every stock & third-party `.acf`* | *`Axis / Buttons: Basic / Adv / Keys / Nullzone` with 6 live emerald axis bars & curves* |

| 1:1 X-Plane 10 `Equipment Failures` 4-Tab Matrix (`v10.8.0`) | 1:1 X-Plane 10 Dialogs Live Workflow (GIF, `v10.8.0`) |
| :---: | :---: |
| ![1:1 XP10 Equipment Failures](docs/assets/screenshots/ui_v108_xp10_equipment_failures_1to1.png) | ![1:1 XP10 Dialogs Live Workflow GIF](docs/assets/screenshots/ui_v108_xp10_dialogs_live_workflow.gif) |
| *`Engines / Instruments / Systems / World`, `Fail at Speed/Time`, `MTBF` & `Fix All Systems`* | *24-frame live workflow cycling `Weather` (CAVOK→Storm) → `Weight & Balance` → 4-Tab `Failures`* |

| 1:1 X-Plane 10 `Weight & Balance and Fuel` (`v10.8.0`) | 1:1 X-Plane 10 `Weather` (3-Layer Clouds & Winds, `v10.8.0`) |
| :---: | :---: |
| ![1:1 XP10 Weight & Balance](docs/assets/screenshots/ui_v108_xp10_weight_balance_1to1.png) | ![1:1 XP10 Weather Dialog](docs/assets/screenshots/ui_v108_xp10_weather_dialog_1to1.png) |
| *Visual CG Envelope (`FWD/AFT`), Per-Tank Wing Fuel & Total Weight vs MTOW bar* | *3-layer clouds, `0°C` freezing level, `CAVOK/IFR/Storm` presets, 3-layer winds & METAR* |

| Saab JA-37 Viggen — True `*_cockpit_INN.obj` (`v10.6.0`) | Bell 206B `INN` Cockpit → `OUT` Chase (GIF, `v10.6.0`) |
| :---: | :---: |
| ![Saab JA-37 Viggen INN 3D Cockpit](docs/assets/screenshots/gfx_v106_viggen_ja37_cockpit_inn.png) | ![Bell 206B INN to OUT Camera GIF](docs/assets/screenshots/ui_v106_bell206_inn_to_out_camera_live.gif) |
| *Swedish Air Force Viggen `VIGGEN37_cockpit_INN.obj` — mirrors, HUD, radar & checklist* | *24-frame 1:1 `view_is_external` split: clean `INN` cockpit → `OUT` exterior with 3D pilot!* |

| ASK-21 Glider — Clean `ASK21_cockpit_INN.obj` (`v10.6.0`) | F-4 Phantom II — Supersonic 3D Cockpit (`v10.6.0`) |
| :---: | :---: |
| ![ASK-21 Clean INN 3D Cockpit](docs/assets/screenshots/gfx_v106_ask21_cockpit_inn_clean.png) | ![F-4 Phantom II 3D Cockpit](docs/assets/screenshots/gfx_v106_f4_phantom_clean_hsi.png) |
| *True `INN` sailplane cockpit from pilot eye (zero `OUT` pilot head) + blue seat & stick* | *F-4 Phantom II fighter cockpit with bolted canopy bow, twin throttles & radar scope* |

| F-4 Phantom II — Supersonic Fighter 3D Cockpit (`v10.4.0`) | Bell 206B Helicopter Live 3D Cockpit (GIF, `v10.4.0`) |
| :---: | :---: |
| ![F-4 Phantom II 3D Cockpit](docs/assets/screenshots/gfx_v104_f4_phantom_fighter_3d_cockpit.png) | ![Bell 206B Helicopter Live 3D Cockpit GIF](docs/assets/screenshots/ui_v104_bell206_helicopter_cockpit_live.gif) |
| *Bolted canopy arch, radar scope, twin throttles & 1:1 bi-directional `xpl-fdm` sync* | *24-frame Bell 206B JetRanger helicopter 3D cockpit in banking flight over Puget Sound* |

| Bell 206B JetRanger — Helicopter 3D Cockpit (`v10.4.0`) | ASK-21 Glider — Sailplane 3D Cockpit (`v10.4.0`) |
| :---: | :---: |
| ![Bell 206B Helicopter 3D Cockpit](docs/assets/screenshots/gfx_v104_bell206_helicopter_3d_cockpit.png) | ![ASK-21 Glider 3D Cockpit](docs/assets/screenshots/gfx_v104_ask21_glider_3d_cockpit.png) |
| *Zero hardcoding: Rotor/Turbine RPM, Torque, GPSMap 296 & guarded Fuel Valve* | *Sailplane instrument pod, yellow tow release, blue airbrake & Total Energy vario* |

| Columbia 400 — 100% Data-Driven G1000 3D Cockpit (`v10.2.0`) | Cirrus TheJet Live 3D Glass Cockpit (GIF, `v10.2.0`) |
| :---: | :---: |
| ![Columbia 400 3D G1000 Cockpit](docs/assets/screenshots/gfx_v102_columbia400_3d_cockpit.png) | ![Cirrus TheJet Live 3D Cockpit GIF](docs/assets/screenshots/ui_v102_cockpit_manipulators_1to1_live.gif) |
| *Zero per-aircraft hardcoding: Columbia 400's dual G1000 PFD/MFD, tapes, HSI & engine arcs alive!* | *24-frame Cirrus TheJet VLJ 3D glass cockpit in banking flight + 100% `ATTR_manip_*` spec* |

| Stinson L-5 Sentinel — Vintage 3D Cockpit (`v10.2.0`) | Cirrus TheJet — Panoramic VLJ 3D Cockpit (`v10.2.0`) |
| :---: | :---: |
| ![Stinson L-5 Vintage 3D Cockpit](docs/assets/screenshots/gfx_v102_stinson_l5_vintage_cockpit.png) | ![Cirrus TheJet 3D Cockpit](docs/assets/screenshots/gfx_v102_cirrus_thejet_3d_cockpit.png) |
| *WWII Stinson L-5 tubular-steel cabin, crinkle panel, fuel selector & live vintage dials* | *Cirrus TheJet panoramic glass flight deck with `CIRRUS` rudder pedals & dual sidesticks* |

| King Air C90B — Dual Independent Garmin 530+430 (`v10.0.0`) | King Air C90B Dual Garmin Workflow (GIF, `v10.0.0`) |
| :---: | :---: |
| ![King Air C90B Dual Independent Garmin](docs/assets/screenshots/gfx_v100_kingair_dual_independent_garmin.png) | ![King Air C90B Dual Garmin Workflow GIF](docs/assets/screenshots/ui_v100_kingair_dual_garmin_workflow.gif) |
| *Top `GNS 530` Moving Map (`n1`) + bottom `GNS 430` `DIRECT-TO (D->)` (`n2`) simultaneously + clean EHSI* | *24-frame live workflow: `COM/VLOC` knob toggle, `D->` → `ENT`, `PROC`, `VNAV`, `OBS` & `MSG` across both units* |

| Baron B58 — 3D Garmin GNS 530 `PROC ILS 16L` (`v10.0.0`) | C172SP — 3D Garmin 430 `DIRECT-TO` + `VLOC` (`v10.0.0`) |
| :---: | :---: |
| ![Baron B58 Garmin 530 PROC Approach](docs/assets/screenshots/gfx_v100_baron58_garmin530_proc_approach.png) | ![C172SP Garmin 430 Direct-To VLOC](docs/assets/screenshots/gfx_v100_c172_garmin430_direct_to_proc.png) |
| *Interactive `PROCEDURES` (`ILS RWY 16L / RNAV 16R / VIS 34R`) + `GPS OBS` on Baron B58's 3D GNS 530* | *C172SP 3D Garmin GNS 430 with cyan `VLOC` knob highlight, `DIRECT-TO` & 1:1 data-driven gauges* |

| King Air C90B — Clean EHSI + Dual Garmin (`v9.8.0`) | Baron B58 Garmin GNS 530 Live Flight (GIF, `v9.8.0`) |
| :---: | :---: |
| ![King Air C90B Clean EHSI Dual Garmin](docs/assets/screenshots/gfx_v98_kingair_c90b_clean_ehsi_dual_garmin.png) | ![Baron B58 Garmin 530 Live Flight GIF](docs/assets/screenshots/ui_v98_baron58_garmin530_live_flight.gif) |
| *Zero `0123456789` leak on Glass EHSI (`HSI_glass_BC`), live `KSEA→SEA→PAE` Dual Garmin & `gen_rotary`* | *24-frame Baron B58 banking flight cycling all 4 Garmin GNS 530 pages + live Turn Coordinator* |

| C172SP 1:1 Turn Coord + Live FMS Garmin 430 (`v9.8.0`) | Baron B58 — Live Garmin GNS 530 Moving Map (`v9.8.0`) |
| :---: | :---: |
| ![C172SP Turn Coord Live FMS Route](docs/assets/screenshots/gfx_v98_c172_turn_coord_garmin_live_route.png) | ![Baron B58 Garmin 530 Moving Map](docs/assets/screenshots/gfx_v98_baron58_garmin530_moving_map.png) |
| *Real `turn-2.png` airplane + `turn-3.png` slip ball banking + live FMS route on 3D Garmin 430* | *Center 3D Garmin GNS 530 live color Moving Map with magenta FMS route & twin-engine gauges* |

| 1:1 Data-Driven C172SP Close-Up Gauges (`v9.6.0`) | Live Close-Up C172SP Gauges & Garmin 430 (GIF, `v9.6.0`) |
| :---: | :---: |
| ![C172SP 1:1 Close-Up Gauges Fixed](docs/assets/screenshots/gfx_v96_c172_closeup_gauges_fixed.png) | ![C172SP Live Close-Up Gauges GIF](docs/assets/screenshots/ui_v96_c172_closeup_live_gauges.gif) |
| *Real `-2.png` Airspeed (`114 kt`), clean `15C / 15:11` Clock/OAT, Fuel/EGT/Oil & Turn Coord* | *24-frame close-up: Airspeed `62→128 kt`, Turn Coord bank, live RPM & Garmin 430 pages* |

| King Air C90B — Dual Live Garmin 530 + 430 (`v9.6.0`) | C172SP Full 1:1 3D Cockpit + Garmin 430 (`v9.6.0`) |
| :---: | :---: |
| ![King Air C90B Dual Garmin 530 + 430](docs/assets/screenshots/gfx_v96_kingair_c90b_dual_garmin_clean.png) | ![C172SP Full 1:1 3D Cockpit](docs/assets/screenshots/gfx_v96_c172_full_cockpit_garmin_1to1.png) |
| *Dual live 3D Garmin (`GNS 530` + `GNS 430`), live `ALT` Transponder & turboprop stack* | *Full C172SP 3D cockpit with universal data-driven gauges & live Garmin GNS 430* |

| 1:1 Live 3D Cockpit Garmin GNS 530 — Baron B58 (`v9.2.0`) | Live 3D Cockpit Garmin GNS 430 Page Cycle (GIF, `v9.2.0`) |
| :---: | :---: |
| ![Baron B58 3D Cockpit Garmin GNS 530](docs/assets/screenshots/gfx_v92_baron58_3d_cockpit_garmin_fpl.png) | ![C172SP 3D Cockpit Garmin 430 Live GIF](docs/assets/screenshots/ui_v92_c172_cockpit_garmin_pages_live.gif) |
| *Real `rad_GPS_530_screen` inside Baron B58 3D cockpit rendering live `ACTIVE FPL` & `COM/VLOC`* | *24-frame C172SP 3D cockpit cycling all 4 Garmin 430 pages (`NAV1/MAP/FPL/NRST`) + COM flip* |

| C172SP 3D Cockpit — Garmin 430 Moving Map (`v9.2.0`) | C172SP Night 3D Cockpit — Glowing `*_LIT` Garmin (`v9.2.0`) |
| :---: | :---: |
| ![C172SP 3D Cockpit Garmin 430 Moving Map](docs/assets/screenshots/gfx_v92_c172_3d_cockpit_garmin_map.png) | ![C172SP Night 3D Cockpit Garmin LIT](docs/assets/screenshots/gfx_v92_c172_3d_cockpit_garmin_night.png) |
| *Live rotating Moving Map inside C172SP 3D Garmin 430 bezel + all 3D analog gauges* | *Nighttime 3D cockpit with self-illuminating `*_LIT` Garmin 430, amber radios & starry sky* |

| 1:1 X-Plane 10 `QuickFlight Setup` + Real `qflite.png` (`v9.0.0`) | X-Plane 10 QuickFlight → Live Flight Flow (GIF, `v9.0.0`) |
| :---: | :---: |
| ![1:1 X-Plane 10 QuickFlight Setup](docs/assets/screenshots/ui_v90_xp10_quickflight_setup_1to1.png) | ![X-Plane 10 QuickFlight to Cockpit GIF](docs/assets/screenshots/ui_v90_xp10_quickflight_to_cockpit_live.gif) |
| *Real `Resources/bitmaps/qflite.png` weather/time tiles, `interface.png` palette & green `Fly`* | *24-frame live cycle of real `qflite.png` time-of-day presets (Morning→Night) → Flight!* |

| 1:1 X-Plane 10 `Rendering Options` (`v9.0.0`) | 1:1 X-Plane 10 `Data Input & Output` Matrix (`v9.0.0`) |
| :---: | :---: |
| ![1:1 X-Plane 10 Rendering Options](docs/assets/screenshots/ui_v90_xp10_rendering_options_1to1.png) | ![1:1 X-Plane 10 Data Input & Output](docs/assets/screenshots/ui_v90_xp10_data_input_output_1to1.png) |
| *Authentic X-Plane 10 brushed-charcoal `STUFF TO DRAW`, `TEXTURE & DETAIL` & `VRAM`* | *Classic X-Plane 10 `[1] UDP [2] Disk [3] Graph [4] Cockpit` matrix + live green `Data Output`* |

| 1:1 X-Plane 11 Main Menu Welcome Screen (`v8.8.0`) | 1:1 X-Plane 11 Full UI Navigation Flow (GIF, `v8.8.0`) |
| :---: | :---: |
| ![1:1 XP11 Main Menu](docs/assets/screenshots/ui_v88_xp11_main_menu_1to1.png) | ![1:1 XP11 UI Navigation Flow GIF](docs/assets/screenshots/ui_v88_xp11_ui_navigation_live.gif) |
| *Left-docked `OPENXPLANE 11` menu, cyan `RESUME LAST FLIGHT`, Top Icon Bar & B747-400* | *24-frame live flow: Main Menu → Flight Config → 7-Tab Settings → In-Flight HUD* |

| 1:1 X-Plane 11 7-Tab `Settings → Graphics` (`v8.8.0`) | 1:1 X-Plane 11 7-Tab `Settings → Data Output` (`v8.8.0`) |
| :---: | :---: |
| ![1:1 XP11 Settings Graphics](docs/assets/screenshots/ui_v88_xp11_settings_graphics_1to1.png) | ![1:1 XP11 Settings Data Output](docs/assets/screenshots/ui_v88_xp11_settings_data_output_1to1.png) |
| *Unified 7-tab modal (`General..Keyboard`), two-column Metal GPU sliders & cyan `Done`* | *Exact 4-column X-Plane 11 `Data Output` telemetry matrix (`Cockpit / Disk / Graph / UDP`)* |

| 1:1 Pop-Out Garmin G1000 PFD Glass Cockpit (`v8.6.0`) | Live Banking Garmin G1000 PFD + Cessna 172SP (GIF, `v8.6.0`) |
| :---: | :---: |
| ![Pop-Out Garmin G1000 PFD](docs/assets/screenshots/ui_v86_g1000_pfd_glass_cockpit.png) | ![Live Banking Garmin G1000 PFD GIF](docs/assets/screenshots/ui_v86_g1000_pfd_banking_live.gif) |
| *Tilting horizon, Flight Director, IAS/ALT tapes, 360° HSI compass rose & softkeys* | *24-frame live banking Cessna 172SP with real-time animated G1000 PFD horizon, tapes & HSI* |

| ASK-21 Glider + 3D Thermal Updraft Column (`v8.6.0`) | F-22A Raptor Sunset Afterburners & Vortices (`v8.6.0`) |
| :---: | :---: |
| ![ASK-21 Glider 3D Thermal Column](docs/assets/screenshots/gfx_v86_ask21_glider_thermal_column.png) | ![F-22A Raptor Puget Sound Sunset](docs/assets/screenshots/gfx_v86_fa22_raptor_puget_sunset.png) |
| *Schleicher ASK-21 thermaling inside golden 3D rising updraft rings over Puget Sound* | *F-22A Raptor stealth bank at golden sunset with twin Mach diamonds & wingtip vortices* |

| 1:1 Pop-Out Boeing 737/747 FMC / CDU (`v8.4.0`) | KC-130 Hercules Storm & 3D Lightning (GIF, `v8.4.0`) |
| :---: | :---: |
| ![Pop-Out Boeing FMC CDU](docs/assets/screenshots/ui_v84_boeing_fmc_cdu_popout.png) | ![KC-130 Hercules Storm Lightning GIF](docs/assets/screenshots/ui_v84_c130_storm_lightning_live.gif) |
| *`ACT RTE 1 LEGS`, LSK `1L–6L/1R–6R`, mode keys & lit green `EXEC` over Zibo 737-800X* | *24-frame KC-130 Hercules with refueling drogue banking through flashing 3D lightning + HUD* |

| KC-130 Hercules & 3D Forked Lightning (`v8.4.0`) | Zibo Boeing 737-800X Twilight Climb (`v8.4.0`) |
| :---: | :---: |
| ![KC-130 Hercules Puget Sound Storm](docs/assets/screenshots/gfx_v84_c130_hercules_puget_storm.png) | ![Zibo B737-800X Twilight Climb](docs/assets/screenshots/gfx_v84_b738_zibo_night_ksea_climb.png) |
| *Lockheed KC-130 (`C-130.acf`) + refueling drogue amid forked 3D cloud-to-ground lightning* | *Zibo Boeing 737-800X climbing into starry Puget Sound dusk with port/starboard nav spill* |

| 1:1 Pop-Out Garmin GNS 530 Avionics Bezel (`v8.2.0`) | Saab JA-37 Viggen Live 3D Wingtip Vortices (GIF, `v8.2.0`) |
| :---: | :---: |
| ![Pop-Out Garmin GNS 530 Avionics](docs/assets/screenshots/ui_v82_gns530_popout_avionics.png) | ![Saab JA-37 Viggen Live 3D Vortices GIF](docs/assets/screenshots/ui_v82_viggen_ja37_vortices_live.gif) |
| *Live `COM/VLOC` swap, magenta `KSEA→SEA→PAE` GPS map, CDI bar & bezel buttons* | *24-frame Saab JA-37 Viggen bank with spinning `Ctrl+M` 3D wake vortices + HUD* |

| Saab JA-37 Viggen + 3D Wake Vortex Spirals (`v8.2.0`) | Stinson L-5 Sentinel Bush Flight over Puget Sound (`v8.2.0`) |
| :---: | :---: |
| ![Saab JA-37 Viggen 3D Wake Vortices](docs/assets/screenshots/gfx_v82_viggen_ja37_vortex_trails.png) | ![Stinson L-5 Sentinel Puget Sound](docs/assets/screenshots/gfx_v82_stinson_l5_puget_bush.png) |
| *Swedish Air Force JA-37 Viggen (`21` OBJ8 parts) with counter-rotating 3D wake vortices* | *Stinson L-5 Sentinel (`7` OBJ8 parts, D-Day stripes) low over PNW hills & Puget Sound* |

| 1:1 Local Map (`M`) + IOS & ILS Feathers (`v8.0.0`) | F-4 Phantom II Live `Ctrl+M` 3D Force Vectors (GIF, `v8.0.0`) |
| :---: | :---: |
| ![Local Map IFR Low Enroute & IOS](docs/assets/screenshots/ui_v80_local_map_ifr_ios.png) | ![F-4 Phantom II Live Ctrl+M Force Vectors GIF](docs/assets/screenshots/ui_v80_f4_phantom_ctrl_m_live.gif) |
| *1:1 IFR Low Enroute map with green ILS Localizer Feathers, VOR Roses, AI Traffic & IOS sidebar* | *24-frame F-4 Phantom II high-G roll with live scaling `Ctrl+M` Lift/Drag vectors + HUD* |

| King Air C90B + Iconic `Ctrl+M` 3D Force Vectors (`v8.0.0`) | F-4 Phantom II Twin J79 Afterburners at Sunset (`v8.0.0`) |
| :---: | :---: |
| ![King Air C90B Ctrl+M Blade-Element Vectors](docs/assets/screenshots/gfx_v80_kingair_c90b_ctrl_m_blade_elements.png) | ![F-4 Phantom II Afterburner Puget Sound](docs/assets/screenshots/gfx_v80_f4_phantom_afterburner_puget.png) |
| *Beechcraft King Air C90B with elliptical green Lift, red Drag & yellow Tail `Ctrl+M` vectors* | *McDonnell Douglas F-4 Phantom II (10 native OBJ8 parts) with twin J79 Mach diamonds* |

| 1:1 Airfoil Polar & DataRef Inspector UI (`v7.8.0`) | Live 3D ILS Approach Gates ("Highway in the Sky") (GIF, `v7.8.0`) |
| :---: | :---: |
| ![Airfoil Polar & DataRef Inspector](docs/assets/screenshots/ui_v78_airfoil_polar_dataref_inspector.png) | ![Live 3D ILS Approach Gates GIF](docs/assets/screenshots/ui_v78_ils_gates_approach_live.gif) |
| *Live NACA 2412 `Cl(α)`/`6×Cd(α)` polar curve & searchable 4,095 XPLM DataRef Inspector* | *24-frame Columbia 400 (`N842X`) descending through glowing 3D ILS glideslope gates + live HUD* |

| Columbia 400 + 3D ILS Glideslope Gates at KSEA (`v7.8.0`) | Bell 206B JetRanger III over Puget Sound (`v7.8.0`) |
| :---: | :---: |
| ![KSEA 3D ILS Approach Gates](docs/assets/screenshots/gfx_v78_ksea_ils_3d_approach_gates.png) | ![Bell 206B JetRanger III Puget Sound](docs/assets/screenshots/gfx_v78_bell206_jetranger_puget_sound.png) |
| *Iconic X-Plane 10/11 3° 3D ILS Approach Gates aligned straight down KSEA Runway 16L* | *Turquoise Bell 206B JetRanger III (`HeliJet`) hovering over PNW conifers & Puget Sound* |

| 1:1 XP11 Weather Vertical Profile & Keyboard Ref (`v7.6.0`) | P.180 Ferrari Live 3D Flight Path Ribbon + HUD (GIF, `v7.6.0`) |
| :---: | :---: |
| ![Weather Vertical Profile & Keyboard Ref](docs/assets/screenshots/ui_v76_weather_vertical_profile.png) | ![P.180 Ferrari Live Flight Path Ribbon GIF](docs/assets/screenshots/ui_v76_p180_flight_path_weather_live.gif) |
| *`0..40,000 ft` cloud decks, `0°C` freezing level, QNH (`inHg/hPa`) & live METAR* | *24-frame P.180 Avanti carving a live 3D `Ctrl+P` trajectory ribbon + live HUD* |

| P.180 Avanti Ferrari + 3D Flight Path Ribbon (`v7.6.0`) | Cirrus Vision SF50 (`c4.acf`) Final Approach (`v7.6.0`) |
| :---: | :---: |
| ![P.180 Ferrari 3D Flight Path Ribbon](docs/assets/screenshots/gfx_v76_p180_ferrari_flight_path_ribbon.png) | ![Cirrus Vision SF50 Approach](docs/assets/screenshots/gfx_v76_cirrus_jet_ksea_approach.png) |
| *Iconic X-Plane `Ctrl+P` cyan/magenta 3D trajectory ribbon over Puget Sound & naval fleet* | *V-tail Cirrus Vision SF50 (`N163MV`) on gear-down golden-afternoon final into KSEA* |

| 1:1 Joystick Response Curve, Plugin Admin & Logbook (`v7.4.0`) | Baron B58 Live Animated Six-Pack Gauges & Data Output (GIF, `v7.4.0`) |
| :---: | :---: |
| ![Joystick Curve, Plugin Admin & Logbook](docs/assets/screenshots/ui_v74_joystick_curve_plugins_logbook.png) | ![Baron B58 Live Animated Gauges GIF](docs/assets/screenshots/ui_v74_baron58_flight_gauges_live.gif) |
| *Live 2D cubic S-curve + deadzone band, XPLM Plugin Admin (4,095 DRs) & Pilot Logbook* | *24-frame Baron B58 banking over Puget Sound with live tilting attitude horizon & telemetry* |

| 1:1 VATSIM FSD & Aircraft Systems UI (`v7.4.0`) | NASA North American X-15 Rocket Mesosphere (`v7.4.0`) |
| :---: | :---: |
| ![VATSIM FSD & Aircraft Systems](docs/assets/screenshots/ui_v74_vatsim_aircraft_systems.png) | ![NASA X-15 Rocket Mesosphere](docs/assets/screenshots/gfx_v74_x15_rocket_mesosphere.png) |
| *Side-by-side VATSIM/FSD online network & Electrical/APU/Fuel/Pressurization panel* | *NASA X-15 (`66671`) climbing into the starry mesosphere on XLR99 rocket & Mach diamonds* |

| 1:1 XP11 Multi-Aircraft Thumbnail Card Grid (`v7.2.0`) | Live Replay Scrubber Bar + B747 Landing Playback (GIF, `v7.2.0`) |
| :---: | :---: |
| ![XP11 2-Column Aircraft Icon Grid](docs/assets/screenshots/ui_v72_xp11_aircraft_icon_grid.png) | ![Live Replay Bar B747 Landing GIF](docs/assets/screenshots/ui_v72_replay_bar_landing_playback.gif) |
| *Real X-Plane 10/11 `*_icon*.png` 2-column thumbnail grid (`b738`, `B747`, `ASK21`, `AV8B`)* | *24-frame B747-400 touchdown playback with moving `REPLAY MODE` scrubber & tire smoke* |

| 1:1 Replay Scrubber, Checklists, ATC & Ground Ops (`v7.2.0`) | Lockheed SR-71 Blackbird Mach 3.2 Stratosphere (`v7.2.0`) |
| :---: | :---: |
| ![Replay Scrubber & Dialogs](docs/assets/screenshots/ui_v72_replay_scrubber_atc_checklists.png) | ![SR-71 Blackbird Stratosphere](docs/assets/screenshots/gfx_v72_sr71_mach3_stratosphere.png) |
| *Bottom `REPLAY MODE` timeline bar + live Checklists, ATC/ILS & Ground Services dialogs* | *SR-71 Blackbird (`17978`) at FL650 against glowing electric-blue Earth limb & starfield* |

| 1:1 XP11 Flight Configuration + Real Aircraft Icons (`v7.0.0`) | Live Zibo 737 Cockpit + Updating Data Output UI (GIF, `v7.0.0`) |
| :---: | :---: |
| ![XP11 Flight Config with Real b738_icon11.png](docs/assets/screenshots/ui_v70_flight_config_icons.png) | ![Live Zibo Cockpit & Updating Data Output GIF](docs/assets/screenshots/ui_v70_live_cockpit_flight_flow.gif) |
| *Real `b738_icon11.png` thumbnail in Card 1 over Golden-Hour Seattle & Puget Sound* | *24-frame live climb: Zibo 737-800X glass cockpit + live updating green `Data Output` HUD* |

| 1:1 Non-Overlapping X-Plane 10/11 Dialog Grid (`v7.0.0`) | Golden-Hour B747-400 Departure over Puget Sound (`v7.0.0`) |
| :---: | :---: |
| ![Non-Overlapping XP10/11 Dialogs](docs/assets/screenshots/ui_v70_dialogs_grid_1to1.png) | ![Golden-Hour B747-400 Puget Sound Coast](docs/assets/screenshots/gfx_v70_golden_hour_seattle_coast.png) |
| *Side-by-side `Weight & Balance`, `Rendering Options` & `Equipment Failures` + `Data Output`* | *Deep navy ocean waves, coastal surf, `Conifer0_000.dds` hills, `*_LIT` tail & Mie sunset* |

| True sRGB-Correct 1:1 XP11 Flight Configuration (`v6.8.0`) | Crisp 1:1 XP10/11 Top Menu, Data Output & Zibo 737 (`v6.8.0`) |
| :---: | :---: |
| ![Crisp XP11 Flight Configuration](docs/assets/screenshots/ui_v68_flight_config_crisp.png) | ![Crisp Zibo Cockpit & Data Output](docs/assets/screenshots/ui_v68_cockpit_zibo_crisp_hud.png) |
| *Zero-double-gamma non-sRGB `egui` view alias over deep-blue Puget Sound & `Conifer0_000.dds`* | *Razor-sharp XP10/11 Top Menu Bar, green `Data Output` telemetry & full Zibo 737-800X cockpit* |

| Live Rendering & Failures Dialogs + Ocean/Conifer World (`v6.8.0`) | Linear-Calibrated Puget Sound Ocean & PNW Conifer Flyby (GIF, `v6.8.0`) |
| :---: | :---: |
| ![Rendering & Failures Dialogs](docs/assets/screenshots/ui_v68_weather_rendering_dialogs.png) | ![PNW Ocean & Conifer Flyby GIF](docs/assets/screenshots/gfx_v68_pnw_ocean_conifer_flyby.gif) |
| *Live in-flight `Rendering Options` & `Equipment Failures` dialogs over lush PNW evergreen hills* | *24-frame Metal GPU flyby over deep Pacific Ocean navy water & real XP10 `Conifer0_000.dds` terrain* |

| 1:1 X-Plane 10/11 Top Menu, Data Output & Zibo Cockpit (`v6.6.0`) | 1:1 X-Plane 11 Flight Configuration Launcher (`v6.6.0`) |
| :---: | :---: |
| ![XP10 Cockpit Menu & Data Output](docs/assets/screenshots/ui_xp10_cockpit_menu_data_output.png) | ![XP11 Flight Configuration Launcher](docs/assets/screenshots/ui_xp11_flight_configuration.png) |
| *Live `egui` UI composited on Metal GPU: Top Menu Bar, green `Data Output` block & live Zibo 737-800X* | *4-Card Flight Configuration UI (`Aircraft`, `Location/Gate`, `Weather/Time`, `Mods/Scenery`) over 3D KSEA* |

| Live Local Map (`M`) + Top Menu & Six-Pack Strip (`v6.6.0`) | Upgraded Puget Sound Ocean Water & PNW Terrain (GIF, `v6.6.0`) |
| :---: | :---: |
| ![Live Local Map KSEA](docs/assets/screenshots/ui_local_map_ksea_live.png) | ![Puget Sound Water & Terrain Flyby GIF](docs/assets/screenshots/gfx_puget_sound_water_terrain_flyby.gif) |
| *Interactive KSEA Local Map (VATSIM traffic, FMS magenta route, VORs), Data Output & Cessna 172SP* | *3-octave animated Puget Sound water with Fresnel reflections & Pacific Northwest biome terrain* |

| AV-8B Harrier VTOL Frigate Helideck Landing (GIF, `v6.4.0`) | C-130 "Fat Albert" JATO Rocket Takeoff (GIF, `v6.4.0`) |
| :---: | :---: |
| ![Harrier Frigate VTOL Landing GIF](docs/assets/screenshots/harrier_frigate_vtol_landing.gif) | ![C-130 JATO Rocket Takeoff GIF](docs/assets/screenshots/c130_jato_rocket_takeoff.gif) |
| *3D Perry-Class Frigate stern helideck, collision & Harrier vectored-nozzle VTOL plumes* | *JATO rocket booster physics (`sim/cockpit2/switches/jato_on`), flames & dense white smoke* |

| Saab JA37 Viggen Mach 1.0 Vapor Cone (`v6.4.0`) | Bell 206 External 3D Sling-Load Cargo (`v6.4.0`) |
| :---: | :---: |
| ![Viggen Mach Vapor Cone](docs/assets/screenshots/viggen_mach_vapor_cone.png) | ![Bell 206 Sling-Load Cargo](docs/assets/screenshots/bell206_sling_load_cargo.png) |
| *21 OBJ8 parts, 3D Prandtl-Glauert transonic condensation cone & afterburner* | *Damped 2-axis pendulum sling-load physics, taut cable, yellow harness & orange crate* |

| 8-Engine B-52G NASA Turbojet Climb (GIF, `v6.2.0`) | B747-100 NASA SCA + Space Shuttle Separation (GIF, `v6.2.0`) |
| :---: | :---: |
| ![B-52G NASA 8-Engine Climb GIF](docs/assets/screenshots/b52_nasa_8engine_climb.gif) | ![B747-100 NASA SCA Shuttle Separation GIF](docs/assets/screenshots/shuttle_sca_747_separation.gif) |
| *Iconic 8-engine B-52G NASA climbing through clouds with 8 dark turbojet exhaust trails* | *B747-100 NASA Shuttle Carrier Aircraft & Space Shuttle Orbiter mid-air piggyback release* |

| King Air C90B Under GPU Aurora Borealis (`v6.2.0`) | C-130 Hercules: GPU Rain Rainbow & 3D Bird Flock (`v6.2.0`) |
| :---: | :---: |
| ![King Air Aurora Borealis](docs/assets/screenshots/aurora_borealis_kingair_night.png) | ![C-130 Rainbow & Bird Flock](docs/assets/screenshots/ksea_bird_flock_rainbow_c130.png) |
| *Procedural emerald-green & violet GPU Aurora Borealis curtains over Puget Sound* | *Physical 42° antisolar GPU Rainbow arc, volumetric clouds & 3D flapping bird flock* |

| Bell 206 Offshore Oil Rig Helipad Landing (GIF, `v6.0.0`) | Space Shuttle Mach 8.5 Re-Entry Plasma (GIF, `v6.0.0`) |
| :---: | :---: |
| ![Bell 206 Oil Rig Landing GIF](docs/assets/screenshots/bell206_oil_rig_landing.gif) | ![Space Shuttle Re-Entry Plasma GIF](docs/assets/screenshots/shuttle_reentry_plasma.gif) |
| *3D Puget Sound oil rig, green `H` helipad collision, perimeter lights & rotor downwash* | *Hypersonic aerodynamic skin heating (`skin_temp_c`) & orange-magenta 3D plasma shock sheath* |

| 3D Offshore Oil Rig at Dusk (`v6.0.0`) | Supersonic F-22A Raptor Afterburners & Contrails (`v6.0.0`) |
| :---: | :---: |
| ![Offshore Oil Rig Dusk](docs/assets/screenshots/oil_rig_puget_sound_dusk.png) | ![FA-22A Supersonic Contrails](docs/assets/screenshots/fa22_supersonic_contrails_clouds.png) |
| *Cantilevered yellow `H` helipad, derrick strobe, glowing flare boom & Bell 206 approach* | *F-22A Raptor (`FF AF 03 042`) banking on twin afterburners with wingtip contrails at dusk* |

| F-4 Phantom II Air-to-Air Refueling (GIF, `v5.8.0`) | CL-415 Wildfire Water-Bomb Drop (GIF, `v5.8.0`) |
| :---: | :---: |
| ![Aerial Refueling Rendezvous GIF](docs/assets/screenshots/aerial_refueling_rendezvous.gif) | ![CL-415 Wildfire Water Drop GIF](docs/assets/screenshots/cl415_wildfire_water_drop.gif) |
| *Flexible 3D refueling hose, orange/white drogue basket & live fuel transfer* | *Blazing 3D hillside wildfire + CL-415 cascading 3D water-retardant drop curtain* |

| Air-to-Air Refueling Drogue Contact (`v5.8.0`) | Puget Sound 3D Hot-Air Balloons & Ferry (`v5.8.0`) |
| :---: | :---: |
| ![Aerial Refueling Closeup](docs/assets/screenshots/aerial_refueling_closeup.png) | ![Puget Sound Balloons & Ferry](docs/assets/screenshots/puget_sound_balloons_and_ferry.png) |
| *F-4 Phantom II (`VF-161`) plugged into tanker drogue basket at golden sunset* | *Drifting colorful 3D Hot-Air Balloons, Puget Sound water & Cessna 172SP* |

| B747-400 Engine #2 Fire & 3D Smoke Plume (GIF) | F-4 Phantom II Carrier Steam Catapult Launch (GIF) |
| :---: | :---: |
| ![B747 Engine Fire Plume GIF](docs/assets/screenshots/b747_engine_fire_plume.gif) | ![Carrier Steam Catapult Launch GIF](docs/assets/screenshots/carrier_catapult_steam_launch.gif) |
| *Per-engine fire physics (`>950°C EGT`), orange flame core & billowing black smoke* | *USS Nimitz 3D white steam catapult vapor + twin afterburners & IFLOLS deck lights* |

| Rotating 3D Airport Beacon & FAA Strobes (GIF) | ASK 21 Glider Winch Launch & 3D Tow-Rope (GIF) |
| :---: | :---: |
| ![Airport Beacon Sweep Night GIF](docs/assets/screenshots/airport_beacon_sweep_night.gif) | ![ASK 21 Winch Launch Tow Rope GIF](docs/assets/screenshots/ask21_winch_tow_launch.gif) |
| *Rotating 12 RPM green/white 3D searchlight beams + pulsing red FAA tower strobes* | *Real-time 3D catenary tow-rope sag stretching from glider nose hook to winch* |

| USS Nimitz `IFLOLS` "Meatball" & Full Moon (`v5.6.0`) | Zibo 737-800X + 3D Pushback Tug, Jetway & GPU (`v5.6.0`) |
| :---: | :---: |
| ![USS Nimitz IFLOLS & Full Moon](docs/assets/screenshots/carrier_iflols_night_deck.png) | ![Zibo 737 Ground Services & Fleet](docs/assets/screenshots/xpl_v56_full_fleet_ksea.png) |
| *Procedural Full Moon, green datum bar + live amber Meatball & lit carrier deck* | *3D Pushback Tug + towbar, articulated Jetway at L1, GPU cart & painted `16L`* |

| Night DSF Highways & Moving 3D Cars (GIF, `v5.2.0`) | CL-415 Seaplane Water Spray Wake on Puget Sound (GIF) |
| :---: | :---: |
| ![Seattle Night Highway Traffic GIF](docs/assets/screenshots/seattle_night_highway_traffic.gif) | ![CL-415 Water Spray Takeoff GIF](docs/assets/screenshots/cl415_puget_sound_spray.gif) |
| *Warm-amber streetlights + moving white headlights & red taillights on real DSF roads* | *Bombardier CL-415 planing & lifting off animated Puget Sound waves with 3D spray wakes* |

| KSEA Runway `16L` 3D Designator & Skidmarks (`v5.2.0`) | KSEA & Seattle Night Aerial Overview (`v5.2.0`) |
| :---: | :---: |
| ![KSEA Runway 16L Numbers](docs/assets/screenshots/ksea_runway_16l_numbers.png) | ![KSEA Night City Overview](docs/assets/screenshots/ksea_night_city_overview.png) |
| *FAA/ICAO painted `16L`, threshold piano keys, rubber skidmarks, PAPI & cumulus clouds* | *Glowing `ALSF-2` approach bars, lit Seattle highways, moving cars & starry twilight* |

| Zibo 737-800X Full Live Flight Deck + FMC CDUs (`v5.0.0`) | KSEA 16L Short Final: 3D Skidmarks & Clouds (`v5.0.0`) |
| :---: | :---: |
| ![Zibo Full Live Flight Deck & FMC](docs/assets/screenshots/zibo_full_glass_fmc_live.png) | ![KSEA Runway Skidmarks Approach](docs/assets/screenshots/ksea_runway_skidmarks_approach.png) |
| *ALL 8 displays live: 2× PFD, 2× ND (FMS/TCAS), Upper EICAS, MCP & 2× FMC CDU LEGS* | *3D touchdown rubber skidmarks, aiming points, PAPI, taxi signs & 9-puff cumulus clouds* |

| Boeing 747-400 Wingflex Sunset Takeoff (GIF) | F-4 Phantom II Twin Afterburner Sunset Roll (GIF) |
| :---: | :---: |
| ![B747 Wingflex Sunset Climb GIF](docs/assets/screenshots/b747_wingflex_sunset_climb.gif) | ![F-4 Afterburner Sunset Roll GIF](docs/assets/screenshots/f4_afterburner_sunset_roll.gif) |
| *2nd-order aeroelastic wingflex, spinning tires, gear retraction & sunset halo* | *Supersonic F-4 Phantom II aileron roll with twin afterburners over Puget Sound* |

| Multi-Layer 3D Volumetric Clouds Climb (GIF) | Storm 3D Rain Streaks & Lightning Approach (GIF) |
| :---: | :---: |
| ![3D Volumetric Clouds Climb GIF](docs/assets/screenshots/volumetric_clouds_climb.gif) | ![Storm 3D Rain & Lightning GIF](docs/assets/screenshots/storm_rain_streaks_cockpit.gif) |
| *9-puff sunlit cumulus towers & high altocumulus deck over KSEA & Puget Sound* | *3D world rain streaks, lightning flashes, ALSF-2 strobes & wet-runway PBR* |

| Bell 206 Hover & 3D Rotor Downwash Dust (GIF) | Zibo 737-800X Live MCP, PFD, ND & EICAS |
| :---: | :---: |
| ![Bell 206 Rotor Downwash GIF](docs/assets/screenshots/bell206_rotor_downwash.gif) | ![Zibo Live MCP & Displays](docs/assets/screenshots/zibo_mcp_radios_live.png) |
| *Spinning 3D rotor disc + expanding 3D rotor-downwash dust rings in ground effect* | *Live MCP (`HDG 162 / ALT 10000`), PFD (`250 kt`), ND FMS/TCAS & EICAS (`88.4% N1`)* |

| Zibo 737-800X Live 3D Cockpit Takeoff (GIF) | Night ILS `ALSF-2` "Running Rabbit" Approach (GIF) |
| :---: | :---: |
| ![Zibo Live Cockpit Takeoff GIF](docs/assets/screenshots/zibo_live_cockpit_takeoff.gif) | ![Night ILS ALSF-2 Approach GIF](docs/assets/screenshots/alsf2_night_ils_approach.gif) |
| *Live PFD attitude/IAS/ALT, Upper EICAS N1%/EGT & ND FMS/TCAS in real motion* | *Sequenced flashing ALSF-2 strobes, red side-row bars, PAPI & glowing night flight deck* |

| 3D Pushback Tug, Articulated Jetway & GPU (GIF) | `ALSF-2` Approach Lighting System at KSEA Twilight |
| :---: | :---: |
| ![3D Ground Services Pushback GIF](docs/assets/screenshots/ground_services_pushback.gif) | ![ALSF-2 Approach Lighting KSEA](docs/assets/screenshots/alsf2_approach_lighting.png) |
| *3D Pushback Tug pushing Zibo 737 back while articulated Jetway retracts from L1* | *720m centerline barlets, 300m decision bar, red side-row & green threshold bars* |

| Zibo 737-800X `NORMAL_METALNESS` PBR (KLM) | Live 3D Glass ND: FMS Route & TCAS/VATSIM |
| :---: | :---: |
| ![Zibo 737-800X PBR Metal](docs/assets/screenshots/zibo_737_pbr_metal.png) | ![Zibo 737-800X Live ND FMS/TCAS](docs/assets/screenshots/zibo_nd_fms_route.png) |
| *Cook-Torrance GGX PBR (`NORMAL_METALNESS`), metallic intakes & KSEA skyline* | *Live magenta FMS/Airways route (`KSEA→SEA→OLM→BTG`) & TCAS blips on 3D ND* |

| 3D ATC A\* Taxi Ribbon & Shaded Traffic (GIF) | Wet-Runway PBR & 3D Touchdown Tire Smoke (GIF) |
| :---: | :---: |
| ![3D Traffic & ATC Taxi GIF](docs/assets/screenshots/traffic_and_taxi_live.gif) | ![Touchdown Smoke & Wet Runway GIF](docs/assets/screenshots/touchdown_smoke_and_rain.gif) |
| *Glowing green ATC A\* taxiway path + shaded 3D AI/VATSIM airliners & HDR beacons* | *3D touchdown tire smoke particles + rain-slicked wet-runway PBR reflections* |

| Zibo Boeing 737-800X (XP11 Study-Level, KLM Livery) | Zibo 737-800X 1:1 3D Flight Deck (PBR `*_NML` + 6 CRT) |
| :---: | :---: |
| ![Zibo 737-800X KSEA](docs/assets/screenshots/zibo_737_ksea.png) | ![Zibo 737-800X 3D Cockpit](docs/assets/screenshots/zibo_737_cockpit.png) |
| *Real `b738.acf` + 18 Twkster `.afl` airfoils + full KLM blue livery* | *1:1 PFD, ND, Upper EICAS (N1/EGT/Fuel), ISIS, Dual Clocks, MCP & FMC* |

| Zibo 737-800X Night Flight Deck (`Panel_LIT` + KSEA RWY) | Interactive 3D Cockpit (1:1 Switches & Live Gauges) |
| :---: | :---: |
| ![Zibo 737-800X Night Cockpit](docs/assets/screenshots/zibo_737_cockpit_night.png) | ![3D Cockpit Switches GIF](docs/assets/screenshots/cockpit_switches.gif) |
| *Glowing 6-CRT glass cockpit lined up on lit KSEA Runway 16L* | *Raycasted `ATTR_manip_*` yokes, throttle, mixture, flaps & switches* |

| Boeing 747-400 3D Glass Cockpit (PFD / ND / EICAS) | Night 1:1 Backlit Cockpit (`Panel_LIT` & Radio LEDs) |
| :---: | :---: |
| ![B747 3D Glass Cockpit](docs/assets/screenshots/b747_cockpit_glass.png) | ![Cessna 172SP Night Lit Cockpit](docs/assets/screenshots/cockpit_night_lit.png) |
| *Full 747-400 flight deck with live PFD, ND & 4-engine N1% EICAS* | *Warm amber analog backlighting, live COM/NAV LEDs & starry KSEA night* |

| Boeing 747-400 Night Flight Deck (`*_LIT.dds` + 6 CRT) | Supersonic FA-22A Raptor on Afterburner |
| :---: | :---: |
| ![B747 Night Glass Cockpit](docs/assets/screenshots/b747_cockpit_night.png) | ![FA-22A Raptor Supersonic Afterburner](docs/assets/screenshots/fa22_supersonic_afterburner.png) |
| *Glowing 6-CRT EFIS + native `747Cockpit_*_LIT.dds` overhead & MCP* | *Mach 1+ afterburner, 5th-gen FBW stability, twin plumes & Fighter HUD* |

| Real-Time 2048×2048 PCF Sun Shadows on KSEA | Night Approach, Starfield, Blue Taxiway Lights & PAPI |
| :---: | :---: |
| ![KSEA Runway PCF Shadows](docs/assets/screenshots/ksea_runway.png) | ![KSEA Night Approach](docs/assets/screenshots/ksea_night_approach.png) |
| *2048×2048 directional PCF shadows on `rway_pave.dds` asphalt* | *Procedural Rayleigh twilight, starry night sky, blue taxiway lights & PAPI* |

| Lockheed C-130 Hercules Cargo / Tanker over KSEA | McDonnell Douglas F-4 Phantom II Twin Afterburner |
| :---: | :---: |
| ![C-130 Hercules KSEA](docs/assets/screenshots/c130_hercules_ksea.png) | ![F-4 Phantom II Afterburner](docs/assets/screenshots/f4_phantom_afterburner.png) |
| *4-engine USAF Hercules over KSEA runways, suburbs & USS Nimitz on Puget Sound* | *10 OBJ8 parts, twin afterburner plumes, drag chute & EGPWS terrain radar* |

| Piaggio P.180 Avanti Ferrari Team over KSEA | Cirrus Vision SF50 (TheJet) V-Tail Business Jet |
| :---: | :---: |
| ![P180 Avanti Ferrari](docs/assets/screenshots/p180_avanti_ferrari.png) | ![Cirrus Vision SF50](docs/assets/screenshots/cirrus_thejet_ksea.png) |
| *9 OBJ8 parts, forward canards, twin pusher props, A/T & Anti-Ice* | *6 OBJ8 parts, V-tail dorsal jet, live checklists & KSEA 3D jetways* |

| Beechcraft Baron B58 Golden Sunset (Carrier in Distance) | Beechcraft KingAir C90B Twin-Turboprop Approach |
| :---: | :---: |
| ![Baron B58 Sunset](docs/assets/screenshots/baron_b58_sunset.png) | ![KingAir C90B KSEA](docs/assets/screenshots/kingair_c90b_ksea.png) |
| *10 OBJ8 parts over lit suburbs, twilight sky, stars & USS Nimitz on Puget Sound* | *12 OBJ8 parts, twin-turboprop FDM, landing spotlight & KSEA terrain* |

| 3D Aircraft Carrier Deck Ops (USS Nimitz) | Boeing 747-400 FL320 4-Engine Contrails |
| :---: | :---: |
| ![USS Nimitz Carrier Deck Ops](docs/assets/screenshots/carrier_deck_ops.png) | ![B747 FL320 Contrails](docs/assets/screenshots/b747_contrails_cruise.png) |
| *AV-8B Harrier II on 330m carrier deck, 4 arrestor wires, steam catapult & PCF shadows* | *4-engine condensation contrails at 32,000 ft against Rayleigh sky dome* |

| Space Shuttle Endeavour at 55 km Karman Limb | Schleicher ASK 21 Glider Thermal Soaring |
| :---: | :---: |
| ![Space Shuttle Orbit](docs/assets/screenshots/space_shuttle_orbit.png) | ![ASK 21 Glider Soaring](docs/assets/screenshots/ask21_glider_soaring.png) |
| *13 OBJ8 parts, vacuum rocket/RCS physics, blue Earth limb & orbital stars* | *Engine-less 4-part OBJ8 sailplane, 3D thermals, variometer & winch launch* |

| VTOL Vertical Liftoff: Marines AV-8B Harrier II | Boeing 747-400 Takeoff (4× Turbofan + Retract Gear) |
| :---: | :---: |
| ![AV-8B Harrier VTOL Hover](docs/assets/screenshots/av8b_harrier_vtol.png) | ![Boeing 747-400 Takeoff](docs/assets/screenshots/b747_ksea_takeoff.png) |
| *90° vectored jet thrust, hover RCS puff-jets & Rayleigh sky dome* | *18 OBJ8 parts, `.dds` textures, 100% N1 climb & retracting gear* |

| In-Flight 3D Cockpit with Garmin GNS 430 | Cessna 172SP over Textured Seattle / KSEA |
| :---: | :---: |
| ![In-Flight 3D Cockpit](docs/assets/screenshots/cockpit_inflight.png) | ![KSEA City Flyover](docs/assets/screenshots/ksea_city_flyover.png) |
| *Calibrated Six-Pack, GNS 430 GPS, highways, trees & clouds outside* | *`apt_tmp_wet.dds` terrain, highways, 742+ buildings & 4,500 `.for` trees* |

| Boeing 747-400 Takeoff (4× Turbofan + Retract Gear) | Bell 206 JetRanger Helicopter Hover |
| :---: | :---: |
| ![Boeing 747-400 Takeoff](docs/assets/screenshots/b747_ksea_takeoff.png) | ![Bell 206 Helicopter Hover](docs/assets/screenshots/bell206_ksea_hover.png) |
| *18 OBJ8 parts, `.dds` textures, 100% N1 climb & retracting gear* | *Collective lift, cyclic tilt, ground-effect cushion & tail rotor* |

| Live 3D Aerodynamic Force Vectors (`V`) | Cessna 172SP Climb over KSEA & Puget Sound |
| :---: | :---: |
| ![Aerodynamic Force Vectors](docs/assets/screenshots/force_vectors.png) | ![KSEA Climb](docs/assets/screenshots/ksea_climb.png) |
| *Per-blade-element Lift (green), Drag (red) & Thrust (cyan) vectors* | *Real `NACA 2412.afl` polars, animated control surfaces & DSF terrain* |

---

## 🧭 Feature & Parity Matrix (`v9.6.0` — 154/154 Workspace Tests)

| Subsystem | Crate(s) | Status | Highlights |
| :--- | :--- | :---: | :--- |
| **openOMSI + XP11 UI & Controls** | `xpl-config`, `xpl-app` | ✅ Done | 4-Card Flight Configuration Launcher (search, liveries, Cold & Dark, RWY/Gate, **Final ILS 3 NM / Cruise 5,000 ft** instant scenarios, live `scenery_packs.ini` toggles), auto-hiding XP11 menu bar, 1:1 XP keyboard (`F1/F2`, `F5/F6`, `1/2`, `3/4`, `[/]`, `Shift+9/4/8/5`, `Ctrl+Numpad 0..9` persistent Quick-Look, `P` Pause), Landing Rate FPM grades |
| **Native X-Plane 10/11 Formats** | `xpl-formats` | ✅ Done | `.afl` v900, `.acf` v1004 (true `_part/0..7` 3D engine coords, per-element wing twist `_incid_el`, `Vne/Vfe/Mmo`, multi-tank fuel), OBJ8 (`ANIM_*`, `ATTR_manip_*`, `LIGHT_NAMED/CUSTOM`, `.dds`), `apt.dat` v1050 (`120`/`18`/`19`/`20` + `1201/1202` ATC taxi graph & A\*), `lights.txt`, 7z `.dsf`, `library.txt`, `.fac`/`.for`, `earth_nav/fix/awy.dat` |
| **1:1 6-DOF Blade-Element FDM** | `xpl-fdm` | ✅ Done | Independent per-engine `[0..7]` 3D lever-arm physics, Blade-Element Prop (`J`, $\eta(J)$, P-factor, counter-rotating torque, feathering), multi-tank 3D CG lateral/longitudinal balance, Cabin Pressurization & Hypoxia, Carbon Brake Thermal Fade, `Vne/Mmo/Vfe` limits, Microburst Wind Shear, progressive oleo struts, Helicopters, VTOL, Seaplanes, Gliders & Space Shuttle |
| **Interactive 3D Cockpit & Glass** | `xpl-render`, `xpl-app` | ✅ Done | 1:1 hover cursors & `ATTR_manip_*` raycasting, live vector PFD (FD crossbars + ILS LOC/GS), ND (HDG bug), B747 3D FMC CDU, Zibo 737-800X 6-display `Panel_LIT` dimming & visible 3D yokes |
| **3D World, Water & Particles** | `xpl-world`, `xpl-render` | ✅ Done | 2-cascade CSM shadows (`4096×4096` + `2048×2048` 16-tap PCF), 2-octave animated Puget Sound water & sun glitter, HDR light halos, glowing green 3D ATC A\* taxi-route ribbon, wind-oriented 3D windsocks, windshield rain/lightning/wipers, 3D particles (touchdown tire smoke, FL280 contrails, wingtip vortices) |
| **IFR, VNAV, ATC & Failures** | `xpl-fdm`, `xpl-app` | ✅ Done | Full ATC lifecycle (`Delivery → Ground A* Taxi → Tower → Departure → ILS → Gate`), FMS **VNAV & Top-of-Descent (T/D)**, Coupled ILS Autoland, Per-Tank Weight & Balance, Expanded Equipment Failures (`ENG 1..N`, Packs, Pitot, Flaps) |
| **VATSIM, Audio, HOTAS & XPLM 3.0** | `xpl-net`, `xpl-audio`, `xpl-xplm` | ✅ Done | Native pure-Rust **VATSIM / IVAO FSD** TCP client (32-bit PBH, `$FP`, `#TM`, Mode C/IDENT), ForeFlight `XGPS/XATT` & X-Plane UDP (`DATA`/`RREF`/`DREF`/`CMND`), 5-channel 3D spatial audio (Doppler/wind/rain/roll), macOS `IOKit` USB HID HOTAS, **XPLM 3.0 C-ABI** (arrays + object instancing) & embedded pure-Rust **XLua** engine (12 Zibo scripts, 487 commands) |

---

## 🏗️ Modular Architecture (10 Crates)

```text
openxplane/
├── crates/
│   ├── xpl-formats/    # Zero-GPU parsers (.afl, .acf, OBJ8, apt.dat, 7z .dsf, library.txt, .fac/.for, earth_nav/fix/awy.dat)
│   ├── xpl-config/     # openxplane.toml profiles, scenery_packs.ini catalog, liveries/ discovery
│   ├── xpl-dataref/    # Typed X-Plane DataRef bus (sim/flightmodel2/*, sim/cockpit2/*)
│   ├── xpl-world/      # ISA atmosphere, WGS84 <-> ENU projection, multi-tile 1°×1° DSF terrain cache
│   ├── xpl-fdm/        # 6-DOF Blade-Element FDM (Piston/Turboprop/Jet/Helicopter), ILS LOC+GS, Systems, Replay
│   ├── xpl-net/        # Native UDP multiplayer (OXPL v1 binary protocol)
│   ├── xpl-audio/      # Real-time rodio WAV engine & propeller audio engine
│   ├── xpl-xplm/       # XPLM 2.10 C-ABI layer, DataRefs.txt/Commands.txt catalog & POSIX dlopen .xpl loader
│   ├── xpl-render/     # wgpu Metal/Vulkan/DX12 renderer, *_LIT shader, Dynamic Panel.png, PNG/GIF export
│   └── xpl-app/        # winit + egui desktop simulator, Launcher, X-Plane 10 dialogs & HUD
└── docs/               # GitHub Pages website (https://lakomoor.github.io/openxplane/)
```

For a deep dive into the crate boundaries and runtime data flow, see [**ARCHITECTURE.md**](ARCHITECTURE.md).

---

## 🚀 Quickstart

### Prerequisites
- **Rust** 1.80+ (`rustup` / `cargo`)
- An existing installation of **X-Plane 10** (macOS, Linux, or Windows)
- On Linux: `libasound2-dev`, `libx11-dev`, `libwayland-dev`, `libxkbcommon-dev`

### Build & Run
```bash
# Clone the repository
git clone https://github.com/LakoMoor/openxplane.git
cd openxplane

# Launch the openOMSI-style Flight Launcher
cargo run --release -p xpl-app -- --xplane-dir "/path/to/X-Plane 10"

# Skip the Launcher and spawn directly on KSEA Runway 16L
cargo run --release -p xpl-app -- \
  --xplane-dir "/path/to/X-Plane 10" \
  --airport KSEA \
  --quick-start

# Fly the Boeing 747-400 United or Bell 206 JetRanger directly
cargo run --release -p xpl-app -- \
  --xplane-dir "/path/to/X-Plane 10" \
  --aircraft "Aircraft/Heavy Metal/B747-400 United/747-400 United.acf" \
  --quick-start
```

### Testing & Verification
```bash
# Run all 154 workspace unit & integration tests
cargo test --workspace

# Render fresh GPU PNG screenshots & animated GIFs headlessly
cargo run --release -p xpl-app -- \
  --xplane-dir "/path/to/X-Plane 10" \
  --capture-screenshots docs/assets/screenshots
```

---

## 🎮 Controls

| Input | Action |
| :--- | :--- |
| **3D Cockpit Mouse** | **Left-click** toggle switches · **Left-drag** throttle, mixture, flaps, trim & yoke · **Right-drag** free head-look |
| `W` / `S` or `↑` / `↓` | Pitch nose down / up (cyclic pitch on helicopters) |
| `A` / `D` or `←` / `→` | Roll left / right (cyclic roll on helicopters) |
| `Q` / `E` | Rudder & nosewheel steering (anti-torque pedals on helicopters) |
| `Shift` / `Ctrl` (`=` / `-`) | Throttle / Collective pitch up & down |
| `B` / `G` | Toggle wheel brakes / Toggle retractable landing gear |
| `1` / `2` (or `F`) · `3` / `4` | Flaps up / down · Speedbrakes / Spoilers |
| `M` / `P` | Toggle **Local Map** / Toggle **60s Flight Replay** |
| `C` / `V` / `O` / `U` / `R` | Cycle Camera (`Chase`/`Cockpit`/`Orbit`) · Force Vectors · Cabin Doors · Mute Audio · Reset to Runway |

---

## 🤝 Contributing & License

Contributions, bug reports, and format-parser PRs are welcome! Please read [CONTRIBUTING.md](CONTRIBUTING.md) before submitting a pull request.

OpenXPlane is licensed under the **GNU General Public License v3.0 or later** — see [LICENSE](LICENSE) for details.
