# Changelog

All notable changes to **OpenXPlane** are documented in this file.

## [12.0.0] - 2026-12-20 (Landmark Release: 1:1 `Aircraft → Open Livery`, Interactive 4-Mode `Location → Local Map` & Universal Turboprop/Multi-Engine Instrument Resolver — 181/181 Tests)

### Added & Improved
- **1:1 X-Plane 10 `Aircraft → Open Livery` (`crates/xpl-formats/src/lib.rs`, `crates/xpl-render/src/lib.rs`, `crates/xpl-app/src/main.rs`)**:
  - Added `DiscoveredLivery` & `discover_aircraft_liveries(aircraft_dir)` scanning `<aircraft_dir>/liveries/*` + case-insensitive subdirectory texture override priority (`<livery>/objects/<sub/>`, `<livery>/Objects/`, `<livery>/`) in `SceneRenderer::load_aircraft_with_livery` + classic `Aircraft → Open Livery...` hot-swap dialog (verified on Cessna 172SP `skyhawk waves` & 75-part 4K Zibo 737-800X `AXP KLM PH-BXW 737-800`).
- **1:1 Interactive 4-Mode `Location → Local Map` (`crates/xpl-config/src/lib.rs`, `crates/xpl-app/src/main.rs`)**:
  - Added `Xp10LocalMapMode` (`Textured`, `Sectional`, `Low Enroute`, `High Enroute`) & `local_map_screen_to_world_m`, click/drag aircraft teleport on the map canvas, live `Altitude / Speed / Heading / Pitch` sliders modifying `xpl-fdm` in real time, and one-click `NAV1 ILS 110.30 / VOR SEA 116.80` navaid tuning.
- **Universal Turboprop & Multi-Engine Instrument Resolver (`crates/xpl-render/src/panel.rs`)**:
  - Added generic `eng_rnd_<X>` → `engine_<X>` mapping (`ITT`, `Torque`, `N1`, `N2`, `CHT`, `MP`, `EPR`) + `ins_fuel_round_tape`, `ins_chrono_bc`, `ins_atmo_temp_dig`, `ann_fuel_press_lo`, `ann_inverter_off`, `ann_auto_ignit_on` — lighting up all 12 twin-turboprop dials (`93/169` resolved, **`64` live animated**) on **Beechcraft King Air C90B** (+3 unit tests — **181/181 workspace tests passing!**).
- **Metal GPU Landmark Showcase (`--capture-showcase-v120`)**:
  - Captured and visually verified `ui_v120_xp10_open_livery_c172_skyhawk_waves.png`, `gfx_v120_b738_klm_livery_live_swap.png`, `ui_v120_xp10_interactive_local_map_1to1.png`, `gfx_v120_king_air_c90b_turboprop_gauges_1to1.png`, and `ui_v120_live_livery_swap_and_local_map.gif`.

## [11.8.0] - 2026-12-20 (Exhaustive 1:1 X-Plane 10 Kind→Bitmap Resolver, Live EFIS MFD Map, Hi-Res 3× Garmin 430 Unit-1 Sync, 1:1 `Rendering Options` & `Ctrl+M` 3D Flight Model Force Vectors — 178/178 Tests)

### Added & Improved
- **Exhaustive 1:1 X-Plane 10 Instrument Kind→Bitmap Resolver, Live MFD Map & 3× Garmin 430 (`crates/xpl-render/src/panel.rs`)**:
  - Added full Plane Maker kind→bitmap aliases & naming rules: `rad_transponder_*` → `transponder_*`, `EFIS_{hdg,alt,spd,vvi}_disp` → `efis_disp_*`, `EFIS_map_s_*` → `map_s_*`, `horiz_gls_*` → `horizon_glass_*`, `horiz_{elec,vac}_flag*` / `horiz_small*` → `horizon_*`, `ins_HSI_gls_*` → `hsi_glass_*`, `ott_*_ann` → `ott_ann_*`, `ann_*` short→full, `*_nodig` suffix stripping (`asi_preset_BC_nodig`, `asi_adap_GA_nodig`), and `vvi{2,3,5,6}k_*` → `vvi_{2000,3000,5000,6000}_*`.
  - Added `AnimRole::EfisMap` rendering a live X-Plane 10 Moving Map MFD (heading, concentric range arcs, FMS route legs `KSEA → SEA → PAE`, TCAS overlay, range readout) directly onto `map_s_BC/GA/HM`.
  - Fixed single-Garmin Unit-1 synchronization (separate bezel/screen indices) and added proportional `1× / 2× / 3×` font scaling in `render_garmin_430_screen_ext` so `430×240` 3D UV Garmin screens render razor-sharp 1:1.
  - Upgraded `AnimRole::AutopilotDisp` to show live `altitude_dial_ft` (`3500`) and `heading_dial_deg_mag_pilot` (`185`).
- **1:1 Classic X-Plane 10 `Settings → Rendering Options` (`crates/xpl-config/src/lib.rs`, `crates/xpl-app/src/main.rs`)**:
  - Added `Xp10RenderingOptions` (2-column X-Plane 10 dialog: `Texture Resolution`, `Trees`, `Objects`, `Roads`, `Cars`, `World Detail Distance`, `Shadow Detail`, `Water Reflection`, `HDR Rendering`, `Atmospheric Scattering`, `Volumetric Fog`, `Runways Follow Terrain Contours`, `Lateral FOV 45°..100°`, live VRAM MB readout) wired live to `SceneRenderer`.
- **Iconic X-Plane 10 `Special → Show Flight Model (Ctrl+M)` (`crates/xpl-render/src/lib.rs`, `crates/xpl-app/src/main.rs`)**:
  - Added `append_flight_model_vectors_3d` rendering real-time 3D Blade-Element green Lift vectors, red Drag vectors, yellow vertical-tail Side Force vectors, and cyan per-engine Thrust vectors directly on every `.acf` wing element and engine mount (+3 unit tests — **178/178 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v118`)**:
  - Captured and visually verified `gfx_v118_c172_full_radio_stack_xpdr_ap_1to1.png`, `gfx_v118_p180_avanti_full_glass_pfd_mfd_1to1.png`, `gfx_v118_ask21_full_instruments_1to1.png`, `ui_v118_xp10_rendering_options_and_flight_model_vectors.png`, and `ui_v118_p180_glass_and_flight_model_vectors_live.gif`.

## [11.6.0] - 2026-12-20 (1:1 Universal X-Plane 10 Mechanical Dial & Multi-Column Sprite Engine: `P acf/_cus_rnd_*` Limits, `.txt` Pivots & Pendulum, Multi-Col `-2.png` Slicing & `-4.png` Font-Atlas Guard — 175/175 Tests)

### Added & Improved
- **Universal `.acf` Custom Round-Gauge Limits (`crates/xpl-formats/src/acf.rs`)**:
  - Added `CustomGaugeLimit` and parsed Plane Maker `P acf/_cus_rnd_{use,lo_val,hi_val,lo_ang,hi_ang}/<0..49>` directly from every `.acf` file so all round/side engine & system needles (`RPM`, `EGT`, `FF`, `OilT`, `OilP`, `Battery Amps`, `Vacuum/Suction`, `N1/N2`, `ITT`, `TRQ`, `CHT`, `MP`, `HydP`, `AOA`, `ASI`, `VVI`) sweep their exact Plane Maker arcs with zero per-aircraft hardcoding.
- **1:1 X-Plane 10 Multi-Column `-2.png` Slicer, `.txt` Metadata & `-4.png` Font-Atlas Guard (`crates/xpl-render/src/panel.rs`)**:
  - Added `SpriteImage::slice_column` and pre-sliced every standard X-Plane 10 multi-column `-2.png` sheet:
    - **Turn Coordinator** (`turn-2.png` 2-col + `turn.txt` pendulum): left half miniature airplane rotated `+90° + bank`, right half black slip-skid ball inside curved tube, `turn-3.png` static foreground ring (`D.C. ELEC. / L / R` + cage marks) on top.
    - **Twin Fuel Gauge** (`fuel_round_twin_GA-2.png` 2-col + `fuel_round_twin_GA.txt` `-37, 0` pivot): independent left/right white needles pivoting from `±37 px` cleanly across the `0..26` arcs.
    - **Airspeed Indicator** (`ASI_*-2.png` 3-col / 2-col): centered Col 0 needle with zero floating red/amber bugs.
    - **Artificial Horizon** (`horizon_*-2.png` 6-col): rotating `l1` pitch card + rotating `l3` bank-angle ring + static Col 0 `-v-` orange reference on top.
    - **Altimeter** (`alt_*-2.png` 4-col): 10,000-ft disk + 1,000-ft broad arrow + 100-ft slender needle drawn cleanly over the `29.92` Kollsman window.
    - **VSI / Variometer** (`VVI_*-2.png` 3-col), **Directional Gyro** (`DG-1/2/3.png` with orange bug + static airplane), **Mechanical HSI** (`HSI_*-2.png` 6-col Col 0 course arrow), **VOR OBS** (`VOR_*-2.png` 6-col CDI + GS bars), and **ADF/RMI** (`24×84` 2-col yellow pointer).
  - Fixed `sqr_bat_amp` → `sqr_batt_amps` & `ins_suction` → `suction_ga` resolution, stopped `is_font_strip` from filtering horizontal `44×8`/`60×8` needles, wired live `sim/time/local_time_sec` on `ins_chrono_GA` + `acf/_tailnum` on `ins_tailnum`, added universal `should_skip_layer4_font_atlas` + uppercase `COCKPIT/` & `ORBITER_horz`/`Orbiter_vert` support (+3 unit tests — **175/175 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v116`)**:
  - Captured and visually verified `gfx_v116_c172_gauges_1to1_closeup.png`, `gfx_v116_f4_phantom_crystal_clean_hsi.png`, `gfx_v116_p180_avanti_clean_hsi_cockpit.png`, `gfx_v116_ask21_clean_vario_cockpit.png`, and `ui_v116_c172_and_f4_gauges_live_bank.gif`.

## [11.4.0] - 2026-12-20 (1:1 X-Plane 10 `Aircraft & Situations` — 9 Live Special Starts & AI Fleet + Universal 3D Cockpits on Space Shuttle Orbiter & P.180 Avanti II Ferrari — 172/172 Tests)

### Added & Improved
- **1:1 X-Plane 10 `Aircraft → Aircraft & Situations` (`xpl-config/src/lib.rs`, `xpl-app/src/main.rs`)**:
  - Added `Xp10SpecialStart` (all 9 iconic X-Plane 10 scenarios: `Carrier Catapult Shot`, `Carrier Final Approach`, `Frigate Helipad`, `Oil Rig Helipad`, `Glider Winch`, `Glider Aero-Tow`, `B-52 / SCA Air-Drop`, `Space Shuttle Final Approach`, `Forest Fire Water-Bomber`) and 3-tab `Xp10SituationsState` (`Special Starts`, `Other Aircraft`, `Saved Situations`) with live `launch_special_start(...)` execution in `xpl-fdm` (+2 unit tests `xp10_special_starts_catalog_and_params` & `xp10_ai_aircraft_count_bounds_1to1` — **172/172 workspace tests passing!**).
- **Case-Insensitive `Objects/` Resolution & Exotic 3D Cockpit Verification (`xpl-render/src/lib.rs`, `--capture-showcase-v114`)**:
  - Added case-insensitive `objects`/`Objects` lookup in `SceneRenderer::load_aircraft` and verified zero-hardcoding 3D cockpits on **NASA Space Shuttle Orbiter (`Orbiter_Cockpit.obj`)** and **Piaggio P.180 Avanti II Ferrari Team (`avanti_COCKPIT_INN.obj`)**.
  - Captured and published `ui_v114_xp10_aircraft_situations_1to1.png`, `gfx_v114_space_shuttle_3d_cockpit.png`, `gfx_v114_p180_avanti_ferrari_cockpit_inn.png`, and `ui_v114_p180_avanti_cockpit_live_flight.gif`.

## [11.2.0] - 2026-12-20 (Real World `apt.dat` Global Search, 3° ILS Final Spawner, 1:1 `Date & Time`, 1:1 5-Channel `Sound` Mixer & Full Top Menu Bar Wiring — 170/170 Tests)

### Added & Improved
- **1:1 X-Plane 10 `Date & Time` & 5-Channel `Sound Settings` (`xpl-config/src/lib.rs`, `xpl-app/src/main.rs`)**:
  - Added `Xp10DateTimeState` (Month/Day, Local/UTC GMT conversion, live sun-phase labels `Dawn / Daylight / Golden Hour / Twilight / Night (LIT Active)`, `Track Real Date & Time`) and `Xp10SoundSettings` (5 independent channel gains `Master / Engine / Avionics / Wind / ATC` + `Verbal ATC` / `Text ATC`) (+2 unit tests `xp10_date_time_utc_conversion_and_sun_phases` & `xp10_sound_mixer_effective_gain_1to1` — **170/170 workspace tests passing!**).
- **Real Worldwide `apt.dat` Search & Stabilized 3° ILS Final Spawner (`xpl-fdm/src/lib.rs`, `xpl-app/src/main.rs`)**:
  - Wired `Select Global Airport (apt.dat)` directly to `xpl_formats::search_airports` scanning the unmodified global `apt.dat` (30,000+ worldwide airports) and added `BladeElementFdm::reset_on_final_approach` spawning any aircraft stabilized on a 3° ILS glideslope (`3 nm` / `10 nm Final`) or at a `Ramp Start` gate.
  - Wired all top menu bar items (`Aircraft → Open Aircraft`, `Location → Select Global Airport`, `Environment → Weather`, `Environment → Date & Time`, `Settings → Sound`, `Sound → Sound Settings & Mixer`).
- **Metal GPU Showcase (`--capture-showcase-v112`)**:
  - Captured and published `ui_v112_xp10_world_apt_dat_search_1to1.png`, `ui_v112_xp10_date_time_golden_hour_1to1.png`, `ui_v112_xp10_sound_mixer_1to1.png`, and `ui_v112_xp10_day_to_night_datetime_live.gif`.

## [11.0.0] - 2026-12-08 (Landmark Release: 1:1 Classic X-Plane 10 `Select Global Airport`, `Open Aircraft (.acf Browser)` & 5-Tab `Joystick & Equipment` — 168/168 Tests)

### Added & Improved
- **1:1 X-Plane 10 `Select Global Airport` & `Joystick` Models (`xpl-config/src/lib.rs`)**:
  - Added `Xp10StartLocation` (`RunwayThreshold`, `RampStart`, `FinalApproach3Nm`, `FinalApproach10Nm`) with exact 3° ILS glideslope spawn math (`compute_final_spawn_offset_m`), `Xp10GlobalAirportState` (`filtered_indices()`), `XP10_JOYSTICK_TABS`, and `xp10_nullzone_curve(raw, nullzone, nonlinearity)` (+2 unit tests `xp10_global_airport_3nm_10nm_glideslope_spawn` & `xp10_joystick_nullzone_and_response_curve` — **168/168 workspace tests passing!**).
- **1:1 Classic X-Plane 10 Core Menu Windows (`xpl-app/src/main.rs`)**:
  - Implemented `Location → Select Global Airport (apt.dat)` (live ICAO/name search, runway picker, `Ramp Start`, `3 nm / 10 nm Final Approach`, emerald `Go to this Airport` button).
  - Implemented `File → Open Aircraft (.acf Browser)` (category tabs `All / General Aviation / Heavy Metal / Fighters / Helicopters / Gliders`, scrollable `.acf` catalog, instant aircraft reload).
  - Upgraded `Settings → Joystick & Equipment` to the authentic 5-tab X-Plane 10 dialog (`Axis`, `Buttons: Basic`, `Buttons: Adv`, `Keys`, `Nullzone`) with 6 live emerald axis bars and response curve visualizer.
- **Metal GPU Landmark Showcase (`--capture-showcase-v110`)**:
  - Captured and published `ui_v110_xp10_select_global_airport_1to1.png`, `ui_v110_xp10_open_aircraft_browser_1to1.png`, `ui_v110_xp10_joystick_5tabs_1to1.png`, and `ui_v110_xp10_airport_aircraft_joystick_live.gif`.

## [10.8.0] - 2026-12-08 (1:1 Classic X-Plane 10 System Dialogs: 4-Tab `Equipment Failures`, Visual CG `Weight & Balance and Fuel`, and 3-Layer `Weather` — 166/166 Tests)

### Added & Improved
- **1:1 X-Plane 10 `Xp10FailureMatrix` & `Xp10WeightBalanceState` (`xpl-config/src/lib.rs`)**:
  - Added `Xp10FailureMode` (`AlwaysWorking`, `Failed`, `FailAtSpeed(f32)`, `FailAtTime(f32)`), 4-tab `Xp10FailureMatrix` (`Engines`, `Instruments`, `Systems`, `World`, `MTBF`, `evaluate()`, `fix_all()`), and `Xp10WeightBalanceState` (CG envelope `cg_norm()`, per-tank fuel, lateral imbalance, MTOW check) (+2 unit tests `xp10_failure_matrix_triggers_and_fix_all` & `xp10_weight_balance_cg_envelope_math` — **166/166 workspace tests passing!**).
- **1:1 Classic X-Plane 10 Dialogs (`xpl-app/src/main.rs`)**:
  - Upgraded `Equipment Failures` to the 4-tab X-Plane 10 matrix with color-coded statuses, `MTBF` slider, and emerald `Fix All Systems` button wired directly to `xpl-fdm`.
  - Upgraded `Weight & Balance and Fuel` with a visual **CG Envelope** (`FWD (-12") .. AFT (+12")`), per-tank wing fuel sliders, and **Total Weight / MTOW** progress bar.
  - Upgraded `Weather` with `CAVOK / Scattered / Low IFR / Thunderstorm` presets, Visibility (`SM`), Precipitation/Storminess, Runway Condition (`DRY / DAMP / WET`), and 3-layer winds.
- **Metal GPU Classic Dialogs Showcase (`--capture-showcase-v108`)**:
  - Captured and published `ui_v108_xp10_weather_dialog_1to1.png`, `ui_v108_xp10_weight_balance_1to1.png`, `ui_v108_xp10_equipment_failures_1to1.png`, and `ui_v108_xp10_dialogs_live_workflow.gif`.

## [10.6.0] - 2026-12-08 (1:1 X-Plane 10 `*_cockpit_INN.obj` vs `*_cockpit_OUT.obj` Visibility Split, Universal Digit-Strip Filter & Saab JA-37 Viggen 3D Cockpit — 164/164 Tests)

### Added & Fixed
- **1:1 X-Plane 10 `*_cockpit_INN.obj` vs `*_cockpit_OUT.obj` Visibility Split (`xpl-render/src/lib.rs`, `xpl-app/src/main.rs`)**:
  - Added `Obj8Visibility { Always, InteriorOnly, ExteriorOnly }` and updated `load_aircraft` to load **both** `*_cockpit_INN.obj` (`InteriorOnly`) and `*_cockpit_OUT.obj` (`ExteriorOnly`), filtered dynamically by `sim/graphics/view/view_is_external` (`0.0` in Cockpit View, `1.0` in Chase/Orbit/Tower).
  - Completely eliminates 3D external pilot heads blocking interior cockpits on **Bell 206B**, **ASK-21**, **Saab JA-37 Viggen**, and every third-party X-Plane 10 aircraft using the standard `INN`/`OUT` split (+1 test `cockpit_inn_out_visibility_rule_1to1`).
- **Universal Raw Digit-Glyph Strip Guard (`xpl-render/src/panel.rs`)**:
  - Added `is_digit_glyph_strip(w, h)` (`h <= 48 && w >= 60 && w >= h * 5`) guarding static layer bakes and `Heading` `l3`/`l4` layers so raw `0123456789` font sheets never bleed onto analog gauges (+1 test `digit_glyph_strip_filter_blocks_raw_font_sheets` — **164/164 workspace tests passing!**).
- **Metal GPU `INN`/`OUT` Showcase (`--capture-showcase-v106`)**:
  - Captured and published `gfx_v106_viggen_ja37_cockpit_inn.png`, `gfx_v106_f4_phantom_clean_hsi.png`, `gfx_v106_ask21_cockpit_inn_clean.png`, and `ui_v106_bell206_inn_to_out_camera_live.gif`.

## [10.4.0] - 2026-12-08 (Universal 1:1 Bi-Directional 3D Cockpit-to-Physics Sync + Cross-Category Verification: Bell 206B Helicopter, F-4 Phantom II Fighter & ASK-21 Glider — 162/162 Tests)

### Added & Improved
- **Universal 1:1 Bi-Directional 3D Cockpit ↔ `xpl-fdm` Sync (`crates/xpl-fdm/src/lib.rs`)**:
  - Extended `FlightControls` and `apply_cockpit_dataref` to handle ALL standard X-Plane 10 multi-engine & systems datarefs (`throttle_ratio_all` / `[0..7]`, `mixture_ratio_all` / `[0..7]`, `prop_ratio_all` / `[0..7]`, `gear_handle_down`, `flap_handle_deploy_ratio`, `speedbrake_ratio`, `parking_brake_ratio`, `aileron_trim`, `rudder_trim`, Cold & Dark `battery_on`, `avionics_power_on`, `ignition_key[0]`, `fuel_tank_selector`, `carb_heat_ratio` / `ice_surfce_heat_on`).
  - Added `FlightControls::publish_cockpit_actuators(&self, dr)` called automatically inside `BladeElementFdm::publish_datarefs` so keyboard/joystick/autopilot inputs animate every 3D lever, gear handle, flap lever, trim wheel, and switch in real time across any aircraft (+2 unit tests `cockpit_datarefs_drive_multiengine_gear_flaps_and_brakes_1to1` & `cockpit_cold_and_dark_battery_magneto_starter_sync` — **162/162 workspace tests passing!**).
- **Cross-Category 3D Cockpit Metal GPU Showcase (`--capture-showcase-v104`)**:
  - Verified universal 3D cockpits across 3 distinct aircraft classes: **Bell 206B JetRanger III** (Helicopter), **McDonnell Douglas F-4 Phantom II** (Supersonic Fighter), and **Schleicher ASK-21** (Glider) (`gfx_v104_bell206_helicopter_3d_cockpit.png`, `gfx_v104_f4_phantom_fighter_3d_cockpit.png`, `gfx_v104_ask21_glider_3d_cockpit.png`, and `ui_v104_bell206_helicopter_cockpit_live.gif`).

## [10.2.0] - 2026-12-08 (100% X-Plane 10 `ATTR_manip_*` 3D Cockpit Manipulator Specification + Multi-Aircraft Verification: Columbia 400 G1000, Cirrus TheJet & Stinson L-5 — 160/160 Tests)

### Added & Fixed
- **100% Complete X-Plane 10 `ATTR_manip_*` OBJ8 Parser (`xpl-formats/src/obj8.rs`)**:
  - Added full 1:1 variants and exact token-index parsing for `CommandKnob` (`ATTR_manip_command_knob` with both `cmd_pos` and `cmd_neg`), `CommandSwitch` (`ATTR_manip_command_switch_up_down` / `left_right`), `AxisKnob` (`ATTR_manip_axis_knob` / `axis_switch_*` with exact `toks[5]` dataref & `click_delta`/`hold_delta`), `DragAxisPix` (`ATTR_manip_drag_axis_pix`), and `DragRotate` (`ATTR_manip_drag_rotate` with exact `toks[10..11]` range & `toks[14]` dataref) (+2 unit tests `parse_all_xp10_cockpit_manipulator_types` & `parse_real_kingair_and_c172_cockpit_manipulators_1to1` — **160/160 workspace tests passing!**).
- **Universal Click, Drag & Mouse-Wheel Execution (`xpl-app/src/main.rs`)**:
  - Wired all 5 new manipulator types into hover cursor icons (`manip_to_egui_cursor`), hover tooltips, `Cockpit Switches 1:1`, Left-Click, Drag (`CursorMoved`), and **Mouse-Wheel scroll tuning** (`WindowEvent::MouseWheel` driving `garmin_n1`/`garmin_n2` rotary knobs, `AxisKnob`, `DragAxisPix`, `DragRotate`, and 3-way switches on ANY stock or third-party aircraft!).
- **Multi-Aircraft Universal 3D Cockpit Showcase (`--capture-showcase-v102`)**:
  - Verified zero-hardcoding 3D cockpits on **Columbia 400** (live dual Garmin G1000 PFD/MFD!), **Cirrus TheJet**, and **Stinson L-5 Sentinel** (`gfx_v102_columbia400_3d_cockpit.png`, `gfx_v102_cirrus_thejet_3d_cockpit.png`, `gfx_v102_stinson_l5_vintage_cockpit.png`, and `ui_v102_cockpit_manipulators_1to1_live.gif`).

## [10.0.0] - 2026-12-08 (Landmark Release: 1:1 Dual-Unit Interactive 3D Garmin GNS 530 & GNS 430 — All 48 `g430n1_*`/`g430n2_*` Commands, `D->` Direct-To, `PROC`, `VNAV`, `OBS` & `MSG` — 158/158 Tests)

### Added & Improved
- **Complete 1:1 Dual-Unit Garmin GNS 530 / GNS 430 State Machine (`xpl-config`, `xpl-app`)**:
  - Added `Xp10GarminUnitState` (instantiated independently as `garmin_n1` and `garmin_n2`) handling **all 48 authentic X-Plane 10 3D cockpit manipulator commands** (`sim/GPS/g430n1_*` and `sim/GPS/g430n2_*`: `com_ff`, `nav_ff`, `nav_com_tog`, `coarse_up/down`, `fine_up/down`, `cdi`, `obs`, `msg`, `fpl`, `vnav`, `proc`, `direct`, `menu`, `clr`, `ent`, `cursor`, `zoom_in/out`, `chapter_up/dn`, `page_up/dn`) (+1 test `xp10_dual_garmin_48_commands_and_direct_to`).
- **Independent Dual-Screen 3D Cockpit Rendering & All 8 Authentic Garmin Pages (`xpl-render/src/panel.rs`)**:
  - Updated `DynamicPanelCompositor::update` to track Garmin unit index (`0` → `g430n1` COM1/NAV1, `1+` → `g430n2` COM2/NAV2) so multi-Garmin aircraft (King Air C90B and any third-party `.acf`) render two completely independent live 3D Garmin screens simultaneously.
  - Added `render_garmin_430_screen_ext(...)` with cyan `COM` / `VLOC` tuning highlight (`nav_com_tog`), `GPS OBS` badge, and Pages `4..7` (`DIRECT-TO`, `PROC`, `VNAV`, `MSG`) (+1 test `garmin_430_renders_direct_to_proc_vnav_msg_pages` — **158/158 workspace tests passing!**).
- **Metal GPU Landmark Showcase (`--capture-showcase-v100`)**:
  - Captured and published `gfx_v100_kingair_dual_independent_garmin.png`, `gfx_v100_c172_garmin430_direct_to_proc.png`, `gfx_v100_baron58_garmin530_proc_approach.png`, and `ui_v100_kingair_dual_garmin_workflow.gif`.

## [9.8.0] - 2026-12-08 (Universal `gen_rotary`/`gen_annun`/`gen_rolling`, Clean Glass EHSI, 1:1 `turn-2/3.png` Turn Coordinator & Live FMS Route on 3D Garmin 430/530 — 156/156 Tests)

### Fixed & Added
- **Universal Generic Instrument & Glass EHSI Engine (`xpl-render/src/panel.rs`)**:
  - Added `AnimRole::GenRotary` + `blit_rotary_frame(...)` discrete sprite-strip slicer supporting `gen_rotary`, `gen_annun`, and `gen_annunc`, plus routed `gen_rolling` to `AnimRole::GenLed` and suppressed raw `-1.png` font/strip bakes for generic instruments.
  - Classified X-Plane 10's glass HSI (`ins_HSI_gls_BC` / `HSI_glass_BC`) as `AnimRole::EfisHsi` with clean CRT interior clearing — completely eliminating the `0123456789` font-sheet (`HSI_glass_BC-4.png`) bleed on King Air C90B and any third-party glass-HSI aircraft.
  - Upgraded `AnimRole::TurnCoord` to rotate the real `turn-2.png` (`l2`) miniature airplane by `bank_rad` and shift the real `turn-3.png` (`l3`) slip ball horizontally by `slip_px`.
  - Connected `render_garmin_430_screen` directly to `&self.nd_overlay` (`NdOverlay::route_pts_nm`) so both 3D **Garmin GNS 430** and **Garmin GNS 530** display live FMS waypoints (`KSEA → SEA → PAE → KPAE`) on Page 2 (`FPL`) with compact formatting for narrow bezels (+2 unit tests `gen_rotary_frame_slicer_selects_exact_frame` & `garmin_430_renders_live_fms_route_waypoints` — **156/156 workspace tests passing!**).
- **Metal GPU Multi-Aircraft Showcase (`--capture-showcase-v98`)**:
  - Captured and published `gfx_v98_kingair_c90b_clean_ehsi_dual_garmin.png`, `gfx_v98_c172_turn_coord_garmin_live_route.png`, `gfx_v98_baron58_garmin530_moving_map.png`, and `ui_v98_baron58_garmin530_live_flight.gif`.

## [9.6.0] - 2026-12-08 (Universal 1:1 Data-Driven X-Plane 10 Cockpit, `.txt` Pivots, Transponder/Autopilot/Systems Command Registry & Dual-Garmin King Air C90B — 154/154 Tests)

### Fixed & Added
- **1:1 Universal Data-Driven 3D Cockpit Panel Engine (`xpl-render/src/panel.rs`)**:
  - Fixed `AnimRole::Airspeed` to use X-Plane 10's real `-2.png` (`inst.l2`) needle sprite so Airspeed needles rotate accurately on ALL X-Plane 10 aircraft (e.g., `114 kt` on C172SP).
  - Fixed `AnimRole::SmallEngineGauge` (`Fuel`, `EGT`, `FF`, `Oil T/P`, `Vac`, `Amp`) to blit real `-2.png` / `-3.png` needle sprites strictly inside the dial (`clip_r * 0.90`), completely eliminating protruding orange lines.
  - Split `ClockOat` into distinct `AnimRole::Clock` (`ins_chrono*`) and `AnimRole::Thermo` (`ins_thermo*`) — eliminating the duplicate overlapping `15C / 15:11` box.
  - Fixed `AnimRole::TurnCoord` by removing the hardcoded white square and using real sprite layers (`l1` airplane, `l2` slip ball shifted by `slip_deg`).
  - Added `render_transponder_3d` (live 4-digit squawk, `STBY/ON/ALT`, flashing `IDNT`) and `parse_instrument_txt_pivot` for standard X-Plane 10 `.txt` instrument specs (+2 tests `transponder_3d_panel_renders_squawk_and_ident` & `panel_txt_pivot_and_clock_thermo_separation`).
- **Universal X-Plane 10 3D Cockpit Command Registry (`xpl-config`, `xpl-app`)**:
  - Added `Xp10AutopilotXpdrState` (`execute_xp10_autopilot_xpdr_command`) and `Xp10SystemsSwitches` (`execute_xp10_universal_command`) wired to all 3D cockpit `ATTR_manip_command` buttons for any stock or third-party aircraft (+2 tests `xp10_autopilot_and_transponder_3d_commands_1to1` & `xp10_universal_cockpit_command_registry` — **154/154 workspace tests passing!**).
- **Metal GPU Close-Up & Dual-Garmin Showcase (`--capture-showcase-v96`)**:
  - Captured and published `gfx_v96_c172_closeup_gauges_fixed.png`, `gfx_v96_c172_full_cockpit_garmin_1to1.png`, `gfx_v96_kingair_c90b_dual_garmin_clean.png`, and `ui_v96_c172_closeup_live_gauges.gif`.

## [9.2.0] - 2026-12-08 (1:1 Live In-Cockpit 3D Garmin GNS 430 & GNS 530 Avionics Engine — 4 Pages, Night LIT & All `sim/GPS/g430n1_*` Commands — 150/150 Tests)

### Added & Improved
- **1:1 In-Cockpit 3D Garmin GNS 430 & GNS 530 Avionics Engine (`xpl-config`, `xpl-render`, `xpl-app`)**:
  - Wired all authentic X-Plane 10 3D cockpit manipulator commands (`sim/GPS/g430n1_com_ff`, `g430n1_nav_ff`, `g430n1_cdi`, `g430n1_zoom_in/out`, `g430n1_page_up/dn`, `g430n1_fpl`, `sim/radios/stby_com1_*`, `stby_nav1_*`) via `execute_xp10_garmin_command` (+1 test `xp10_garmin_430_cockpit_commands_1to1`).
  - Added `rad_gps_530` / `rad_gps_530_screen` classification (lighting up Baron B58's center **Garmin GNS 530**!) and upgraded `render_garmin_430_screen` in `DynamicPanelCompositor` to render all 4 live pages (`NAV 1 CDI`, `NAV 2 Color Moving Map`, `FPL Active Flight Plan`, `NRST Nearest Airports`) directly onto both `Panel.png` and `*_LIT` emissive textures (+1 test `garmin_430_renders_all_4_live_cockpit_pages` — **150/150 workspace tests passing!**).
- **Metal GPU 3D Cockpit Showcase (`--capture-showcase-v92`)**:
  - Captured and published `gfx_v92_baron58_3d_cockpit_garmin_fpl.png`, `gfx_v92_c172_3d_cockpit_garmin_map.png`, `gfx_v92_c172_3d_cockpit_garmin_night.png`, and `ui_v92_c172_cockpit_garmin_pages_live.gif`.

## [9.0.0] - 2026-12-08 (Landmark Release: 100% Authentic X-Plane 10 1:1 UI — QuickFlight Setup with Real `qflite.png` Tiles, `interface.png` Palette, Rendering Options & Data Input/Output — 148/148 Tests)

### Added & Improved
- **100% Authentic X-Plane 10 Classic UI Theme & `QuickFlight Setup` (`xpl-config`, `xpl-app`)**:
  - Sampled authentic X-Plane 10 brushed-charcoal & emerald-green palette (`XP10_METAL_BG`, `XP10_METAL_PANEL`, `XP10_GREEN_BTN`, `XP10_GLASS_HELP`) from `Resources/bitmaps/interface.png` and added exact UV tile slicing (`qflite_tile_uv`) for the real `Resources/bitmaps/qflite.png` (`512x512` 3×4 grid) loaded dynamically at runtime (+2 tests `xp10_qflite_uv_tiles_valid_and_non_overlapping` & `xp10_classic_palette_and_quickflight_state` — **148/148 workspace tests passing!**).
  - Rendered **1:1 X-Plane 10 `QuickFlight Setup`** (real `qflite.png` Weather & Time-of-Day tiles + green `Fly with these options` button), **X-Plane 10 `Rendering Options`** (`STUFF TO DRAW`, `TEXTURE & DETAIL`, `SPECIAL VIEWING OPTIONS`), and **X-Plane 10 `Data Input & Output`** (`UDP / Disk / Graph / Cockpit`).
- **Metal GPU 1:1 X-Plane 10 UI Showcase (`--capture-showcase-v90`)**:
  - Captured and published `ui_v90_xp10_quickflight_setup_1to1.png`, `ui_v90_xp10_rendering_options_1to1.png`, `ui_v90_xp10_data_input_output_1to1.png`, and `ui_v90_xp10_quickflight_to_cockpit_live.gif`.

## [8.8.0] - 2026-12-08 (1:1 X-Plane 11 UI Overhaul: Main Menu Welcome Screen, Unified 7-Tab Settings, 4-Column Data Output Matrix & Top Icon Toolbar — 146/146 Tests)

### Added & Improved
- **1:1 X-Plane 11 Main Menu & Unified 7-Tab Settings Modal (`xpl-config`, `xpl-app`)**:
  - Added `Xp11SettingsTab` (7 tabs: `General | Sound | Graphics | Network | Data Output | Joystick | Keyboard`), `DataOutputRow`, `Xp11SettingsState`, and `live_ias_knots` (+2 tests `xp11_settings_7_tabs_and_data_output_rows` & `xp11_live_ias_and_main_menu_state` — **146/146 workspace tests passing!**).
  - Rendered the full-height left-docked **1:1 X-Plane 11 Main Menu (Welcome Screen)** (`RESUME LAST FLIGHT` cyan primary button, `NEW FLIGHT`, `LOAD SAVED FLIGHT`, `FLIGHT SCHOOL`, `SETTINGS`, `QUIT`) and the centered **7-Tab `Settings` Modal** with two-column `Graphics` controls, 4-column `Data Output` telemetry matrix (`Show in Cockpit / Disk / Data Graph / Network UDP`), and cyan `Done` button.
- **1:1 X-Plane 11 Top Menu Bar Icon Toolbar & Zero Stray Overlays (`xpl-app`)**:
  - Added right-side quick-action buttons (`ATC`, `Map`, `Flight Config`, `⚙ Settings`), live `IAS` readout, and gated `Flight Controls` on `show_hud_panel` to eliminate stray overlapping bars.
- **Metal GPU 1:1 UI Showcase (`--capture-showcase-v88`)**:
  - Captured and published `ui_v88_xp11_main_menu_1to1.png`, `ui_v88_xp11_settings_graphics_1to1.png`, `ui_v88_xp11_settings_data_output_1to1.png`, and `ui_v88_xp11_ui_navigation_live.gif`.

## [8.6.0] - 2026-12-08 (1:1 Pop-Out Garmin G1000 PFD, 3D Thermal Updraft Columns, ASK-21 Glider & F-22A Raptor — 144/144 Tests)

### Added & Improved
- **1:1 X-Plane 11 Pop-Out Garmin G1000 Primary Flight Display (`xpl-config`, `xpl-app`)**:
  - Added `G1000PfdState` (`step_heading`, `step_altitude`, `altitude_capture_armed`, +1 test `g1000_pfd_heading_wrap_and_alt_capture`) and rendered the live `GARMIN G1000 — PRIMARY FLIGHT DISPLAY (PFD)` pop-out window with tilting artificial horizon, pitch ladder, magenta Flight Director V-bars, rolling IAS/ALT tapes, 360° HSI compass rose, top `NAV1 / AP YD FD / COM1` banner, and bottom softkeys.
- **3D Rising Thermal Updraft Columns for Glider Soaring (`xpl-render`)**:
  - Added `append_thermal_updraft_column_3d` emitting 6 rising golden-amber thermal rings and 2 helical updraft streamlines (+1 test `thermal_updraft_column_3d_rises_to_cloud_base` — **144/144 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v86`)**:
  - Captured and published `ui_v86_g1000_pfd_glass_cockpit.png`, `ui_v86_g1000_pfd_banking_live.gif`, `gfx_v86_ask21_glider_thermal_column.png`, and `gfx_v86_fa22_raptor_puget_sunset.png`.

## [8.4.0] - 2026-12-08 (1:1 Pop-Out Boeing FMC / CDU, 3D Forked Cloud-to-Ground Lightning Bolts, KC-130 Hercules & Zibo B737-800X — 142/142 Tests)

### Added & Improved
- **1:1 X-Plane 10/11 Pop-Out Boeing 737/747 FMC / CDU (`xpl-config`, `xpl-app`)**:
  - Added `FmcCduPage` (`Legs`, `InitRef`, `Prog`) and `FmcCduState` (+1 test `fmc_cdu_page_switching_and_scratchpad`) and rendered the interactive `BOEING 737/747 FMC — CDU` pop-out unit with `ACT RTE 1 LEGS`, LSK `1L–6L / 1R–6R` keys, mode buttons (`INIT REF`, `RTE`, `CLB`, `CRZ`, `DES`, `LEGS`, `PROG`, `CLR`), live scratchpad, and glowing green `EXEC` indicator.
- **3D Forked Cloud-to-Ground Lightning Bolts (`xpl-render`)**:
  - Added `append_lightning_bolt_3d` emitting jagged electric-white cores with violet-blue plasma halo branches down to ground level (+1 test `lightning_bolt_3d_reaches_ground_with_branches` — **142/142 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v84`)**:
  - Captured and published `ui_v84_boeing_fmc_cdu_popout.png`, `gfx_v84_c130_hercules_puget_storm.png`, `gfx_v84_b738_zibo_night_ksea_climb.png`, and `ui_v84_c130_storm_lightning_live.gif`.

## [8.2.0] - 2026-12-07 (1:1 Pop-Out Garmin GNS 530 Avionics Bezel, 3D Wingtip Wake Vortex Spirals, Saab JA-37 Viggen & Stinson L-5 Sentinel — 140/140 Tests)

### Added & Improved
- **1:1 X-Plane 10/11 Pop-Out Garmin GNS 530 Avionics Unit (`xpl-config`, `xpl-app`)**:
  - Added `Gns530State` (`swap_com`, `swap_vloc`, `toggle_cdi`), `format_ete_mmss` (+1 test `gns530_frequency_swap_and_ete_math`), and the interactive `GARMIN GNS 530 — GPS / NAV / COM` pop-out bezel with live `COM/VLOC` frequency swaps, magenta `KSEA → SEA → PAE` moving map, `DTK/DIS/GS/ETE` readout, CDI deviation bar, and tactile bezel buttons (`CDI`, `OBS`, `MSG`, `FPL`, `PROC`, `D→`, `MENU`, `CLR`, `ENT`).
- **Iconic X-Plane `Ctrl+M` (Cycle 2) 3D Counter-Rotating Wingtip Wake Vortex Spirals (`xpl-render`)**:
  - Added `append_wingtip_vortex_spirals` emitting counter-rotating red-orange & cyan 3D helical vortex trails with core expansion and downwash sinking (+1 test `wingtip_vortex_spirals_counter_rotate_and_sink` — **140/140 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v82`)**:
  - Captured and published `ui_v82_gns530_popout_avionics.png`, `gfx_v82_viggen_ja37_vortex_trails.png`, `gfx_v82_stinson_l5_puget_bush.png`, and `ui_v82_viggen_ja37_vortices_live.gif`.

## [8.0.0] - 2026-12-07 (Landmark Release: 1:1 Local Map & IOS with ILS Feathers, Iconic Ctrl+M 3D Blade-Element Force Vectors, King Air C90B & F-4 Phantom II — 138/138 Tests)

### Added & Improved
- **1:1 X-Plane 10/11 Local Map (`M`) & Instructor Operator Station (`IOS`) (`xpl-config`, `xpl-app`)**:
  - Added `compute_ils_feather_polygon` (+1 test `ils_localizer_feather_geometry_valid`) and upgraded the `Local Map (IFR Low Enroute / IOS)` dialog with green shaded ILS Localizer Feather Cones on every runway, cyan VOR Compass Roses, EGPWS terrain radar, AI Traffic, magenta FMS route, and a dedicated right-hand **Instructor Station (IOS)** sidebar (`3 NM Final`, `10 NM Final`, live ALT/IAS/HDG).
- **Iconic X-Plane `Ctrl+M` 3D Blade-Element Aerodynamic Force Vectors (`xpl-render`)**:
  - Added `append_blade_element_force_vectors` emitting 10-station elliptical green Lift vectors, red Drag vectors, cyan wing-spar baselines, and yellow horizontal-stabilizer force vectors (+1 test `blade_element_3d_force_vectors_span_wings` — **138/138 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v80`)**:
  - Captured and published `ui_v80_local_map_ifr_ios.png`, `gfx_v80_kingair_c90b_ctrl_m_blade_elements.png`, `gfx_v80_f4_phantom_afterburner_puget.png`, and `ui_v80_f4_phantom_ctrl_m_live.gif`.

## [7.8.0] - 2026-12-07 (1:1 Airfoil Polar & DataRef Inspector UI, 3D ILS Glideslope Approach Gates, Columbia 400 & Bell 206B JetRanger — 136/136 Tests)

### Added & Improved
- **1:1 X-Plane Airfoil Polar (`Cl/Cd` vs AoA) & Searchable DataRef Inspector UI (`xpl-config`, `xpl-app`)**:
  - Added `sample_naca2412_polar(steps)` (+1 test `airfoil_polar_cl_stall_and_drag_bucket`), unified the `Airfoil Polar & Blade-Element Inspector (NACA 2412)` multi-curve `egui::Painter` window (`Cl(α)` green, `6×Cd(α)` red, live AoA yellow marker), and added the live searchable `DataRef Inspector (4,095 XPLM DataRefs)` window.
- **Iconic X-Plane 10/11 3D ILS Glideslope Approach Gates ("Highway in the Sky") (`xpl-render`)**:
  - Added `append_ils_approach_gates` emitting glowing cyan/emerald 3° glideslope rectangular hoops and centerline lead-in ticks aligned to the runway threshold (+1 test `ils_3d_approach_gates_follow_3deg_glideslope` — **136/136 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v78`)**:
  - Captured and published `ui_v78_airfoil_polar_dataref_inspector.png`, `gfx_v78_ksea_ils_3d_approach_gates.png`, `gfx_v78_bell206_jetranger_puget_sound.png`, and `ui_v78_ils_gates_approach_live.gif`.

## [7.6.0] - 2026-12-07 (1:1 XP11 Weather Vertical Profile UI, 3D Flight Path Trajectory Ribbon, P.180 Ferrari & Cirrus Vision SF50 — 134/134 Tests)

### Added & Improved
- **1:1 X-Plane 11 Weather & Atmosphere Vertical Profile UI (`xpl-config`, `xpl-app`)**:
  - Added `isa_temp_c_at_alt_ft`, `qnh_inhg_to_hpa`, and the `Weather & Atmosphere (1:1 XP11)` dialog with a live `0..40,000 ft` vertical cloud-deck / ISA temperature / `0°C` freezing-level diagram, QNH (`inHg`/`hPa`), and live METAR (+1 test `weather_atmosphere_isa_and_qnh_conversion`).
- **Iconic X-Plane 3D Flight Path Trajectory Ribbon (`Ctrl+P`) (`xpl-render`)**:
  - Added `append_flight_path_ribbon` emitting glowing cyan wingtip rails, magenta centerline spine & bank cross-ribs (+1 test `flight_path_ribbon_builds_valid_3d_segments` — **134/134 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v76`)**:
  - Captured and published `ui_v76_weather_vertical_profile.png`, `gfx_v76_p180_ferrari_flight_path_ribbon.png`, `gfx_v76_cirrus_jet_ksea_approach.png`, and `ui_v76_p180_flight_path_weather_live.gif`.

## [7.4.0] - 2026-12-07 (1:1 XP11 Joystick Curve Graph, Plugin Admin / Logbook / VATSIM / Systems UI Suite, NASA X-15 & Baron B58 Live Gauges — 132/132 Tests)

### Added & Improved
- **1:1 X-Plane 11 Live 2D Joystick Response Curve Graph (`xpl-config`, `xpl-app`)**:
  - Added `sample_joystick_curve(&JoystickConfig, steps)` and an `egui::Painter` 2D plot inside `Joystick & Equipment (USB HID)` showing the shaded deadzone band, cubic S-curve, and live roll-deflection dot (+1 test `joystick_response_curve_monotonic_and_symmetric`).
- **Non-Overlapping Settings & Systems UI Suite (`xpl-app`)**:
  - Arranged `Joystick & Equipment`, `Plugin Admin (XPLM 2.10)`, `Pilot Logbook`, `VATSIM / FSD Online Network`, and `Aircraft Systems (Electrical / APU / Fuel)` in clean side-by-side non-overlapping positions.
- **NASA North American X-15 XLR99 Rocket Mach Diamonds (`xpl-render`)**:
  - Added `ParticleSystem::spawn_rocket_mach_diamonds` (+1 test `x15_rocket_mach_diamonds_particles` — **132/132 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v74`)**:
  - Captured and published `ui_v74_joystick_curve_plugins_logbook.png`, `ui_v74_vatsim_aircraft_systems.png`, `gfx_v74_x15_rocket_mesosphere.png`, and `ui_v74_baron58_flight_gauges_live.gif`.

## [7.2.0] - 2026-12-07 (1:1 XP11 Aircraft Thumbnail Card Grid, Replay Scrubber Timeline Bar, Morning Valley Mist & SR-71 Stratosphere — 130/130 Tests)

### Added & Improved
- **1:1 X-Plane 11 Multi-Aircraft Thumbnail Card Grid (`xpl-app`)**:
  - Upgraded Card 1 of **Flight Configuration** to a 2-column visual aircraft card gallery (`launcher_icon_cache`) displaying real X-Plane 10/11 `*_icon11.png` / `*_icon.png` thumbnails with cyan selection highlights.
- **1:1 X-Plane 10/11 Replay Scrubber Timeline Bar & Non-Overlapping Dialog Suite (`xpl-app`, `xpl-config`)**:
  - Added bottom `REPLAY MODE` transport bar (`|< << ▶/|| >> >|`, live timeline slider, `format_replay_timecode`) and non-overlapping layout for `Interactive Flight Checklists`, `Radio Stack / ATC / Coupled ILS`, and `Airport Ground Services` (+1 test `replay_scrubber_timecode_formatting`).
- **Low-Altitude Morning Valley Mist & SR-71 Stratospheric Flight (`xpl-render/src/shader.wgsl`, `xpl-app`)**:
  - Added height-attenuated coastal/valley morning mist in `fs_main` (+1 test `valley_mist_altitude_attenuation_check` — **130/130 workspace tests passing!**).
- **Metal GPU Showcase (`--capture-showcase-v72`)**:
  - Captured and published `ui_v72_xp11_aircraft_icon_grid.png`, `ui_v72_replay_scrubber_atc_checklists.png`, `gfx_v72_sr71_mach3_stratosphere.png`, and `ui_v72_replay_bar_landing_playback.gif`.

## [7.0.0] - 2026-12-07 (Landmark Release: Real Aircraft Icons in Launcher, Non-Overlapping 1:1 Dialogs, Golden-Hour Coast & Live Cockpit UI GIF — 128/128 Tests)

### Added & Improved
- **Real X-Plane 10/11 Aircraft Icon Previews in Flight Configuration (`xpl-config`, `xpl-render`, `xpl-app`)**:
  - Added `discover_aircraft_icon(acf_path)` resolving unmodified `*_icon11.png` / `*_icon11_thumb.png` / `*_icon.png` thumbnails and `xpl_render::load_png_rgba`, rendering live aircraft previews inside Card 1 of the **Flight Configuration** launcher (+1 test `discover_real_xplane_aircraft_icons`).
- **Non-Overlapping 1:1 X-Plane 10/11 Dialog Grid (`xpl-app`)**:
  - Assigned clean side-by-side `default_pos` coordinates for `Weight & Balance / Fuel`, `Rendering Options`, and `Equipment Failures` so multiple dialogs stay readable simultaneously over the 3D scene.
- **Puget Sound Coastal Surf Foam & Golden-Hour Mie Sunset Glow (`xpl-render/src/shader.wgsl`)**:
  - Added animated coastal shoreline gravel/surf transition around sea level and enhanced Golden-Hour amber-rose Mie twilight scattering (+1 test `coastal_shoreline_and_golden_hour_math` — **128/128 workspace tests passing!**).
- **Metal GPU Landmark Showcase (`--capture-showcase-v70`)**:
  - Captured and published `ui_v70_flight_config_icons.png`, `ui_v70_dialogs_grid_1to1.png`, `gfx_v70_golden_hour_seattle_coast.png`, and `ui_v70_live_cockpit_flight_flow.gif`.

## [6.8.0] - 2026-12-07 (True sRGB-Correct 1:1 X-Plane 11 UI & Linear-Calibrated Conifer/Ocean Graphics — 126/126 Tests)

### Added & Improved
- **Zero-Double-Gamma 1:1 X-Plane 11 UI Pipeline (`xpl-render`, `xpl-app`)**:
  - Initialized `egui_wgpu::Renderer` with `non_srgb_ui_format(config.format)` (`remove_srgb_suffix()`) and added `view_formats: [ui_format]` non-sRGB view aliases on both the live desktop swapchain and offscreen Metal render target — eliminating `egui_wgpu` sRGB warnings and delivering razor-sharp deep-slate X-Plane 11 UI contrast (+2 tests `srgb_and_non_srgb_view_format_mapping`, `xp11_ui_palette_linear_contrast_check` — **126/126 workspace tests passing!**).
- **Real X-Plane 10 `Conifer0_000.dds` Terrain & Linear-Calibrated Deep Pacific Ocean (`xpl-render`, `shader.wgsl`)**:
  - Updated `load_runway_scene_textured` to load unmodified X-Plane 10 `Resources/bitmaps/terrain/forest/Conifer0_000.dds` (fallback `Mixed0_000.dds` -> `apt_tmp_wet.dds`).
  - Calibrated Puget Sound ocean water and Pacific Northwest evergreen/meadow biome albedos in true linear RGB for `Rgba8UnormSrgb` output.
- **Metal GPU Live UI + Graphics Showcase (`--capture-showcase-v68`)**:
  - Captured and published `ui_v68_flight_config_crisp.png`, `ui_v68_cockpit_zibo_crisp_hud.png`, `ui_v68_weather_rendering_dialogs.png`, and `gfx_v68_pnw_ocean_conifer_flyby.gif`.

## [6.6.0] - 2026-12-07 (1:1 X-Plane 10/11 Graphics & Live UI Compositing — 124/124 Tests)

### Added & Improved
- **1:1 Puget Sound Deep Ocean Water & Pacific Northwest Multi-Biome Terrain (`xpl-render/src/shader.wgsl`, `xpl-render`)**:
  - Upgraded `fs_main` water shading to pure 3-octave animated Pacific Ocean navy-teal (eliminating terrain-texture washout) with balanced Schlick Fresnel sky reflections, plus lush Pacific Northwest evergreen forest & sunlit meadow biome splatting (+1 test `xp11_ui_theme_and_water_altitude_helpers`).
- **Headless 3D + `egui` Metal GPU UI Compositor (`xpl-render`)**:
  - Added `SceneRenderer::render_to_rgba_with_ui` and `render_to_png_with_ui` compositing live `egui` paint jobs directly over the 3D Metal framebuffer.
- **1:1 X-Plane 10/11 UI Styling & Classic `Data Output` Telemetry HUD (`xpl-config`, `xpl-app`)**:
  - Added `apply_xplane_ui_style` (high-contrast XP11 dark-slate `#0F1724` + `#0EA5E9` cyan palette) and classic X-Plane 10 green monospace `Data Output` telemetry block (`format_xp10_data_output`) (+1 test `xp10_data_output_formatting_1to1` — **124/124 workspace tests passing!**).
- **Metal GPU Live UI + Graphics Showcase (`--capture-showcase-v66`)**:
  - Captured and published `ui_xp10_cockpit_menu_data_output.png`, `ui_xp11_flight_configuration.png`, `ui_local_map_ksea_live.png`, and `gfx_puget_sound_water_terrain_flyby.gif`.

## [6.4.0] - 2026-12-07 (3D Perry-Class Frigate & Harrier VTOL, JATO Rockets, Helicopter Sling-Load, Mach Vapor Cone & XPWidgets C-ABI — 122/122 Tests)

### Added & Improved
- **3D Perry-Class Frigate (`FFG-7`) Helideck, Harrier VTOL Plumes & Mach Vapor Cone (`xpl-render`)**:
  - Added `FRIGATE_POS`, `frigate_deck_y_at`, `append_frigate_mesh` (hull, bridge superstructure, radar mast, hangar & stern helideck with white `H`), `ParticleSystem::spawn_vtol_hover_plume`, `ParticleSystem::spawn_jato_rocket_smoke`, `AmbientWorldActorKind::MachVaporCone` (`append_mach_vapor_cone_mesh`), and `AmbientWorldActorKind::SlingLoadCargo` (`append_sling_load_cable`) (+1 test `frigate_helideck_and_vtol_mach_cone_geometry`).
- **JATO / RATO Rocket Boosters & Helicopter External Sling-Load Pendulum (`xpl-fdm`)**:
  - Added `JatoBoosterState` (`ignite`, `step`, `sim/cockpit2/switches/jato_on`, `sim/flightmodel/misc/jato_left`) and `SlingLoadState` (damped 2-axis pendulum `step`, `jettison`, `sim/flightmodel/misc/slung_load_weight`) (+2 tests `jato_rocket_booster_thrust_and_burnout`, `helicopter_sling_load_pendulum_and_jettison`).
- **`XPWidgets` Core C-ABI (`xpl-xplm`)**:
  - Exported 9 core `XPWidgets` symbols (`XPCreateWidget`, `XPDestroyWidget`, `XPShowWidget`, `XPHideWidget`, `XPIsWidgetVisible`, `XPSetWidgetDescriptor`, `XPGetWidgetDescriptor`, `XPSetWidgetProperty`, `XPGetWidgetProperty`) (+1 test `xp_widgets_core_c_abi_lifecycle` — **122/122 workspace tests passing!**).
- **Metal GPU Visual Showcase (`--capture-showcase-v64`)**:
  - Captured and published `harrier_frigate_vtol_landing.gif`, `c130_jato_rocket_takeoff.gif`, `viggen_mach_vapor_cone.png`, and `bell206_sling_load_cargo.png`.

## [6.2.0] - 2026-12-07 (GPU Aurora Borealis & Rainbows, Air-Drop / SCA Piggyback Separation, 3D Bird-Strike Flocks & XPLM 3.0 Map/FMS C-ABI — 118/118 Tests)

### Added & Improved
- **Procedural GPU Aurora Borealis & Rain Rainbow (`xpl-render/src/shader.wgsl`, `xpl-render`)**:
  - Wired `SceneRenderer::aurora_intensity` into `weather_fx.w` to render animated emerald-green & violet night Aurora Borealis curtains in `fs_sky`.
  - Added physical 42° antisolar 7-band GPU Rain Rainbow arc when raining with sun above horizon.
- **Air-Drop / SCA Piggyback Separation & 8-Engine Jet Exhaust (`xpl-fdm`, `xpl-render`)**:
  - Added `AirDropState` (`attach_to_carrier`, `release_from_carrier`, `sim/flightmodel/position/airdrop_attached`, `sim/flightmodel/position/airdrop_sep_m`), `AmbientWorldActorKind::ShuttleOrbiter`, and `ParticleSystem::spawn_jet_exhaust_smoke` (+1 test `airdrop_sca_piggyback_separation_physics`).
- **3D Bird-Strike Flock Hazard & Engine Ingestion (`xpl-fdm`, `xpl-render`)**:
  - Added `BirdFlockHazard` (`check_bird_strike` -> engine ingestion failure + `sim/operation/failures/rel_bird_strike`) and `append_bird_flock_mesh` animated flapping 3D V-wing gulls/geese (+2 tests `bird_strike_triggers_engine_failure_dataref`, `bird_flock_and_jet_exhaust_particles`).
- **XPLM 3.0 Map Layer & FMS Entry Read/Write C-ABI (`xpl-xplm`)**:
  - Exported `XPLMGetFMSEntryInfo`, `XPLMSetFMSEntryInfo`, `XPLMSetFMSEntryLatLon`, `XPLMClearFMSEntry`, `XPLMCreateMapLayer`, `XPLMDestroyMapLayer`, `XPLMMapExists`, `XPLMMapProject`, `XPLMMapUnproject` (+1 test `xplm_map_layer_and_fms_entry_rw_c_abi` — **118/118 workspace tests passing!**).
- **Metal GPU Visual Showcase (`--capture-showcase-v62`)**:
  - Captured and published `aurora_borealis_kingair_night.png`, `b52_nasa_8engine_climb.gif`, `shuttle_sca_747_separation.gif`, and `ksea_bird_flock_rainbow_c130.png`.

## [6.0.0] - 2026-12-07 (3D Offshore Oil Rig Helipad, Space Shuttle Re-Entry Plasma & XPLM Messaging/KeySniffer/FMS — 114/114 Tests)

### Added & Improved
- **3D Offshore Oil Rig Helipad & Deck Collision (`xpl-render`)**:
  - Added `OIL_RIG_POS`, `oil_rig_deck_y_at(x, z)`, `append_oil_rig_mesh` (4-leg steel jacket, equipment deck, cantilevered green/yellow `H` helipad, drilling derrick, flare boom), and `append_oil_rig_lights` (green helipad perimeter lights, red derrick obstruction strobe, orange flare boom flame) (+1 test `oil_rig_helipad_mesh_and_deck_collision`).
- **Hypersonic Re-Entry Skin Heating & 3D Plasma Shock Sheath (`xpl-fdm`, `xpl-render`)**:
  - Added `skin_temp_c` + `sim/flightmodel2/misc/skin_temp_c` stagnation thermal heating for Mach > 2.2 re-entry (+1 test `hypersonic_reentry_aerodynamic_heating`).
  - Added `ParticleSystem::spawn_reentry_plasma` emitting glowing orange-magenta 3D plasma shock envelopes around the nose and wing leading edges (+1 test `reentry_plasma_particles_spawn`).
- **XPLM Inter-Plugin Messaging, KeySniffer, Language & FMS C-ABI (`xpl-xplm`)**:
  - Exported `XPLMSendMessageToPlugin`, `XPLMRegisterKeySniffer`, `XPLMUnregisterKeySniffer`, `XPLMGetLanguage`, `XPLMCountFMSEntries`, `XPLMGetDisplayedFMSEntry`, `XPLMGetDestinationFMSEntry` (+1 test `xplm_messaging_key_sniffer_and_fms_c_abi` — **114/114 workspace tests passing!**).
- **Metal GPU Visual Showcase (`--capture-showcase-v60`)**:
  - Captured and published `oil_rig_puget_sound_dusk.png`, `bell206_oil_rig_landing.gif`, `shuttle_reentry_plasma.gif`, and `fa22_supersonic_contrails_clouds.png`.

## [5.8.0] - 2026-12-07 (Air-to-Air Refueling, Wildfire Water-Bombing, 3D Balloons/Ferry & XPLM 2.10+ FlightLoop/Prefs — 110/110 Tests)

### Added & Improved
- **Air-to-Air Refueling Tanker Physics & 3D Hose/Drogue (`xpl-fdm/src/fms.rs`, `xpl-render`)**:
  - Added `AerialTankerState` (`drogue_pos()`, live 12m contact detection & `45 kg/s` fuel transfer) + `append_aerial_refueling_hose` (flexible catenary hose & 8-rib orange/white drogue basket) (+1 test `aerial_refueling_tanker_contact_transfers_fuel`).
- **3D Forest Fire & CL-415 Water-Bomb Drop (`xpl-render`)**:
  - Added `ParticleSystem::spawn_wildfire` (orange flame tongues + dark smoke column) and `ParticleSystem::spawn_water_bomb_drop` (cascading 3D water curtain) (+1 test `wildfire_and_water_bomb_drop_particles`).
- **3D Ambient World Actors: Hot-Air Balloons & Puget Sound Ferry (`xpl-render`)**:
  - Added `AmbientWorldActor` (`HotAirBalloon`, `FerryShip`) & `SceneRenderer::set_ambient_world_actors` (+1 test `ambient_balloons_and_ferry_build_valid_geometry`).
- **XPLM 2.10+ Flight Loop & Prefs C-ABI (`xpl-xplm`)**:
  - Exported `XPLMCreateFlightLoop`, `XPLMScheduleFlightLoop`, `XPLMDestroyFlightLoop`, `XPLMGetPrefsPath`, `XPLMGetDirectorySeparator` (+1 test `xplm_create_flight_loop_and_prefs_path_c_abi` — **110/110 workspace tests passing!**).
- **Metal GPU Visual Showcase (`--capture-showcase-v58`)**:
  - Captured and published `aerial_refueling_rendezvous.gif`, `cl415_wildfire_water_drop.gif`, `aerial_refueling_closeup.png`, and `puget_sound_balloons_and_ferry.png`.

## [5.6.0] - 2026-12-07 (Engine Fire + 3D Plume, Carrier IFLOLS/Steam, Full Moon, Rotating 3D Beacons, Glider Tow-Rope & XPLM Planes/PluginMgr C-ABI)

### Added & Improved
- **Per-Engine Fire `[0..7]`, Fire Extinguisher Bottle & 3D Flame/Smoke Plume (`xpl-fdm`, `xpl-render`)**:
  - Added `engine_fire[0..7]`, `fire_bottle_discharged[0..7]`, `discharge_fire_bottle`, EGT `>950°C` overheat, `sim/cockpit2/annunciators/engine_fires[0..7]` DataRefs, and `ParticleSystem::spawn_engine_fire_plume` (+1 test `engine_fire_overheat_and_extinguisher_bottle`).
- **USS Nimitz `IFLOLS` "Meatball" Optical Landing Lens & 3D Steam Catapult Plumes (`xpl-render`)**:
  - Added `append_carrier_deck_and_iflols_lights` (green datum lights, live 3.5° amber/red Meatball, deck perimeter & stern drop lights) and `ParticleSystem::spawn_catapult_steam` (+1 test `carrier_iflols_and_fire_steam_particles`).
- **Procedural Full Moon & Lunar Atmospheric Halo (`xpl-render/src/shader.wgsl`)**:
  - Added Full Moon disc with procedural lunar maria and silvery-blue night halo in `fs_sky`.
- **Rotating 3D Airport Beacons, FAA Obstruction Strobes & 3D Glider Catenary Tow-Rope (`xpl-render`)**:
  - Added `append_airport_beacon_and_obstruction_lights` (12 RPM dual green/white 3D searchlight cones + pulsing red tower strobes) and `append_glider_tow_rope` (18-segment catenary sag) (+2 tests).
- **XPLM Planes, Speech & Plugin Manager C-ABI (`xpl-xplm`)**:
  - Exported `XPLMCountAircraft`, `XPLMGetNthAircraftModel`, `XPLMSetAircraftModel`, `XPLMSpeakString`, `XPLMGetPluginInfo`, `XPLMIsPluginEnabled`, `XPLMEnablePlugin`, `XPLMDisablePlugin`, `XPLMReloadPlugins` (+2 tests — **106/106 workspace tests passing!**).
- **Metal GPU Visual Showcase (`--capture-showcase-v54` & `--capture-showcase-v56`)**:
  - Captured and published 7 fresh PNGs & 24-frame animated GIFs (`b747_engine_fire_plume.gif`, `carrier_catapult_steam_launch.gif`, `airport_beacon_sweep_night.gif`, `ask21_winch_tow_launch.gif`, `carrier_iflols_night_deck.png`, `moonlit_puget_sound_night.png`, `xpl_v56_full_fleet_ksea.png`).

## [5.2.0] - 2026-12-07 (Night DSF Highway Traffic, 3D Runway `16L`/`34R` Numbers, CL-415 Water Spray & 100/100 Tests)

### Added & Improved
- **Night DSF Highway Streetlights & Animated Moving 3D Cars (`xpl-render`, `xpl-app`)**:
  - Stored local DSF & arterial road segments in `SceneRenderer` and added `append_night_highway_lights_and_cars` emitting warm-amber streetlights + opposing lanes of animated white headlights & red taillights (+1 test `night_highway_lights_and_moving_cars_animate`).
- **3D Painted FAA/ICAO Runway Designator Numbers (`xpl-render`)**:
  - Added `append_runway_designator_glyphs` rendering bold 3D painted runway designators (`16L`, `34R`, `16C`, `34C`) on both ends of every runway with clean centerline clearance.
- **3D Seaplane Water-Spray Wake Particles (`xpl-render`)**:
  - Added `ParticleSystem::spawn_water_spray` emitting twin white foam spray wakes along both sides of the hull during water takeoff/landing (+1 test `seaplane_water_spray_particles_spawn`).
- **XPLM `XPLMGetElapsedTime`, `XPLMGetCycleNumber` & HotKey C-ABI (`xpl-xplm`)**:
  - Exported `XPLMGetElapsedTime`, `XPLMGetCycleNumber`, `XPLMRegisterHotKey`, `XPLMUnregisterHotKey`, and `XPLMCountHotKeys` (+1 test `xplm_versions_elapsed_time_and_hotkeys_c_abi` — **100/100 workspace tests passing!**).
- **Metal GPU Visual Showcase (`--capture-showcase-v52`)**:
  - Captured and published `seattle_night_highway_traffic.gif`, `cl415_puget_sound_spray.gif`, `ksea_runway_16l_numbers.png`, and `ksea_night_city_overview.png`.

## [5.0.0] - 2026-12-07 (Aeroelastic Wingflex, Full Live 3D FMC CDUs, 3D Runway Skidmarks & XPLM Terrain Probe/Camera C-ABI)

### Added & Improved
- **2nd-Order Aeroelastic Wingflex & Speedbrake/Tire DataRefs (`xpl-fdm`)**:
  - Added damped 2nd-order aeroelastic wingflex oscillator (`wing_flex_deg`, `wing_flex_rate_dps`) responding to G-load & wing fuel weight relief, publishing `sim/flightmodel2/wing/wing_flex_deg` & `sim/flightmodel2/wing/speedbrake1_deg[0..1]` (+1 test `aeroelastic_wingflex_and_tire_spin_physics`).
- **Live 3D Captain & FO FMC CDUs (`ACT RTE 1 LEGS`) (`xpl-render/src/panel.rs`)**:
  - Added `draw_zibo_live_fmc_cdu` rendering live active magenta & white FMS/Airways route legs, distances, speed/altitude constraints, and VNAV/LNAV status directly onto both 3D FMC CDU screens (+1 test `zibo_live_fmc_cdu_renders_active_legs`).
- **3D Runway Touchdown Zone Rubber Skidmarks (`xpl-render`)**:
  - Added multi-strip rubber tire skidmarks across both touchdown zones of every paved runway in `append_runway_markings`.
- **XPLM Scenery Terrain Probe & Camera C-ABI (`xpl-xplm`)**:
  - Exported `XPLMCreateProbe`, `XPLMDestroyProbe`, `XPLMProbeTerrainXYZ`, and `XPLMReadCameraPosition` (+1 test `xplm_terrain_probe_and_camera_position_c_abi` — **97/97 workspace tests passing**).
- **Landmark `v5.0.0` Metal GPU Visual Showcase (`--capture-showcase-v50`)**:
  - Captured and published `zibo_full_glass_fmc_live.png`, `ksea_runway_skidmarks_approach.png`, `b747_wingflex_sunset_climb.gif`, and `f4_afterburner_sunset_roll.gif`.

## [4.8.0] - 2026-12-07 (Multi-Layer 3D Volumetric Clouds, 3D Rain/Downwash, Live Zibo MCP/Radios & XPLM Menus/NavAid C-ABI)

### Added & Improved
- **Multi-Layer 3D Sunlit Volumetric Cloud Decks, 3D Rain Streaks & Rotor Downwash (`xpl-render`, `xpl-app`)**:
  - Upgraded `load_volumetric_clouds` to dense 9-puff sunlit cumulus towers (bright tops, cool shadowed bases) plus a high-altitude altocumulus/cirrus deck.
  - Added `append_weather_precip_lines` (3D slanted rain streaks & snowflakes around the aircraft) and `ParticleSystem::spawn_rotor_downwash` (expanding helicopter/VTOL ground-effect dust rings) (+1 test `precip_streaks_and_rotor_downwash_particles`).
- **Live Zibo 737-800X 3D MCP & Radio Stack LEDs (`xpl-render/src/panel.rs`)**:
  - Added `draw_zibo_live_mcp_and_radios` rendering live MCP (`IAS`, `HDG`, `ALT`) and COM1/NAV1/XPDR 7-segment LEDs directly onto the 2048×2048 3D cockpit panel (+1 test `zibo_live_mcp_and_radio_leds_render`).
- **XPLM Menus & NavAid C-ABI (`xpl-xplm`, `xpl-app`)**:
  - Exported `XPLMFindPluginsMenu`, `XPLMCreateMenu`, `XPLMAppendMenuItem`, `XPLMAppendMenuSeparator`, `XPLMDestroyMenu`, `XPLMFindNavAid`, `XPLMGetNavAidInfo`, `XPLMGetFirstNavAid`, `XPLMGetNextNavAid` backed by real `earth_nav.dat` navaids (+1 test `xplm_menus_and_navaid_lookup_c_abi` — **94/94 workspace tests passing**).
- **Metal GPU Visual Showcase (`--capture-showcase-v48`)**:
  - Captured and published `volumetric_clouds_climb.gif`, `storm_rain_streaks_cockpit.gif`, `bell206_rotor_downwash.gif`, and `zibo_mcp_radios_live.png`.

## [4.6.0] - 2026-12-07 (Live Zibo 3D PFD/EICAS, ALSF-2 "Running Rabbit", 3D Pushback/Jetway/GPU & XPLM Window/Command C-ABI)

### Added & Improved
- **Live Study-Level 3D PFD & Upper EICAS (`xpl-render/src/panel.rs`)**:
  - Animated Captain & FO **PFDs** (rotating sky/ground horizon, pitch ladder, magenta Flight Director crossbars, live IAS/ALT/VSI/HDG boxes) and **Upper EICAS** (live ENG1/ENG2 `N1%` arcs/digits & `EGT°C`) directly on 2048×2048 study-level glass panels (+1 test `zibo_live_pfd_and_eicas_render_from_datarefs`).
- **1:1 `ALSF-2` Approach Lighting System with Sequenced Flashing "Running Rabbit" (`xpl-render`, `xpl-app`)**:
  - Added `append_alsf2_approach_lights` rendering 720m 5-light centerline barlets, 300m Decision Bar, red side-row bars, green threshold bar, and animated high-intensity sequenced flashers racing toward the threshold (+1 test `alsf2_approach_lights_animate_running_rabbit`).
- **3D Airport Ground Services (`xpl-render`, `xpl-app`)**:
  - Added `GroundServiceVisuals` & `SceneRenderer::set_ground_services` rendering a **3D Pushback Tug** (with towbar & amber beacon), **3D Articulated Jetway** (telescoping to L1 door), and **3D GPU Cart** (+1 test `ground_services_3d_meshes_build_valid_geometry`).
- **Expanded XPLM C-ABI (`xpl-xplm`)**:
  - Exported `XPLMRegisterCommandHandler`/`UnregisterCommandHandler`, `XPLMGetScreenSize`, `XPLMCreateWindowEx`/`DestroyWindow`/`SetWindowGeometry`/`GetWindowGeometry`/`SetWindowIsVisible`, and `XPLMRegisterDrawCallback`/`UnregisterDrawCallback` (+1 test `xplm_command_handler_window_and_screen_size_c_abi` — **91/91 workspace tests passing**).
- **Metal GPU Visual Showcase (`--capture-showcase-v46`)**:
  - Captured and published `zibo_live_cockpit_takeoff.gif`, `alsf2_night_ils_approach.gif`, `ground_services_pushback.gif`, and `alsf2_approach_lighting.png`.

## [4.4.0] - 2026-12-07 (XP11 `NORMAL_METALNESS` PBR, FMOD `.snd`, Airway Auto-Router, Live 3D ND & Visual Showcase)

### Added & Improved
- **X-Plane 11 `NORMAL_METALNESS` Cook-Torrance GGX PBR & Wet-Runway Reflections (`xpl-formats`, `xpl-render`)**:
  - Parsed `NORMAL_METALNESS` and `GLOBAL_specular` in `Obj8Model` (+1 test `obj8_parses_normal_metalness_and_global_specular`).
  - Upgraded `shader.wgsl` to Cook-Torrance GGX microfacet specular, metallic Fresnel `F0`, sky/horizon IBL reflections, and rain-slicked wet-runway tarmac reflections (`camera.weather_fx.x`).
- **X-Plane 11 FMOD `.snd` & `GUIDs.txt` Parser + Live DataRef Trigger Engine (`xpl-formats/src/snd.rs`, `xpl-app`)**:
  - Pure-Rust parser for `ACF_SOUNDS 1000` (`REQUIRES_BANK`, `BEGIN_SOUND_SPACE`/`AABB`, `BEGIN_SOUND_ATTACHMENT`, `EVENT_START_COND`/`EVENT_END_COND`/`DELTA`/`ABS_DELTA`) + `GUIDs.txt` lookup (+1 test `parse_zibo_fmod_snd_and_evaluate_conditions` verified against real Zibo `b738.snd`).
  - Auto-loads `<aircraft_dir>/fmod/<stem>.snd` on startup, evaluates live DataRef triggers into `xpl-audio`, and displays active bank/trigger counts in **Plugins**.
- **`earth_awy.dat` A\* Airway Auto-Router & Live 3D Glass ND Overlay (`xpl-formats`, `xpl-render`, `xpl-app`)**:
  - Added `find_airway_route` A\* solver over worldwide `earth_awy.dat` airways (+1 test `airway_auto_router_finds_path_in_earth_awy`) + 1-click **Plugins → Auto-Route Airways** presets (`KSEA → KPDX`, `CYVR`, `KGEG`).
  - Added `NdOverlay` & `SceneRenderer::set_nd_overlay` drawing live **magenta FMS/Airways route legs, waypoint diamonds & TCAS/VATSIM traffic blips** directly onto both B747-400 and Zibo 737-800X 3D Glass Cockpit NDs (+1 test `nd_renders_fms_route_and_tcas_blips` — **87/87 workspace tests passing**).
- **Metal GPU Showcase Suite (`--capture-showcase`)**:
  - Captured and published `zibo_737_pbr_metal.png`, `zibo_nd_fms_route.png`, `atc_taxi_traffic_ksea.png`, `traffic_and_taxi_live.gif`, and `touchdown_smoke_and_rain.gif`.

## [4.2.0] - 2026-12-06 (XPLM Custom Data Accessors, System Path & Moving Map VATSIM/FMS Overlay)

### Added & Improved
- **XPLM Custom DataRef Accessors & Plugin Utility C-ABI (`xpl-xplm`)**:
  - Exported `XPLMRegisterDataAccessor` & `XPLMUnregisterDataAccessor` (wiring foreign C `read_f`/`write_f` callbacks directly into `XPLMGetDataf`/`XPLMSetDataf` without holding global locks across FFI boundaries).
  - Exported `XPLMGetSystemPath` (backed by `set_xplm_system_path(&xplane_dir)` on app startup) & `XPLMFindPluginBySignature` (+1 test `xplm_custom_data_accessor_and_system_path`).
- **Moving Map Live VATSIM Pilots & SimBrief `.fms` Route Legs (`xpl-app`)**:
  - Updated the interactive **Local Map (`M`)** to draw active FMS / SimBrief `.fms` magenta route legs & waypoint diamonds plus live **VATSIM** pilots (cyan triangles with Callsign & FL labels) (**83/83 workspace tests passing**).

## [4.1.0] - 2026-12-06 (Shaded 3D Traffic Aircraft Meshes & Scroll-Wheel FOV Zoom)

### Added & Improved
- **Real Shaded 3D Airliner & GA Traffic Meshes (`xpl-render`, `xpl-app`)**:
  - Replaced stick-wireframe AI / Multiplayer / VATSIM / XPLM 3.0 aircraft with batched 3D shaded airliner & GA meshes (`TrafficAircraftInstance`, fuselage, swept wings, tailfin, underwing nacelles) + HDR wingtip nav & beacon lights (+1 test `traffic_3d_meshes_build_valid_geometry`).
- **Scroll-Wheel Camera FOV Zoom (`28°..95°`) Synced with 3D Cockpit Raycasting (`xpl-render`, `xpl-app`)**:
  - Added `SceneRenderer::fov_deg` synchronized across both perspective rendering and `pick_cockpit_manipulator` so 3D cockpit clicks remain pixel-accurate at every zoom level (**82/82 workspace tests passing**).

## [4.0.0] - 2026-12-06 (SimBrief `.fms` Flight Plans, Live X-Plane UDP :49000 / ForeFlight :49002 & XPLM Geo C-ABI)

### Added & Improved
- **SimBrief / Navigraph `.fms` v3 & v11 Flight Plan Parser (`xpl-formats/src/fms_plan.rs`, `xpl-app`)**:
  - Added `parse_fms_plan` & `discover_fms_plans` loading real `Output/FMS plans/*.fms` files directly into `FmsRoute` (VNAV + Moving Map) via **Plugins → Load SimBrief .fms Plan** (+1 test `parse_simbrief_fms_v11_flight_plan`).
- **Live Non-Blocking X-Plane UDP Server (`:49000`) & ForeFlight EFB Broadcast (`:49002`) (`xpl-net`, `xpl-app`)**:
  - Added `XplaneUdpBridge` accepting live `DREF\0` writes, `CMND\0` command triggers, and `RREF\0` telemetry subscriptions from external panels/StreamDeck/AirManager/Little Navmap, while broadcasting ForeFlight `XGPSOpenXPlane` / `XATTOpenXPlane` at 2 Hz (+1 test `xplane_udp_bridge_dref_cmnd_and_rref_loopback`).
- **XPLM Graphics Coordinate C-ABI (`xpl-xplm`)**:
  - Exported `XPLMWorldToLocal` & `XPLMLocalToWorld` backed by `set_xplm_world_origin` for **xPilot / Swift / BetterPushback** (+1 test `xplm_world_to_local_roundtrip` — **81/81 workspace tests passing**).

## [3.9.0] - 2026-12-06 (3D VATSIM / XPLM 3.0 Traffic, Smooth 6-DOF Quick-Look & Flight Strip HUD)

### Added & Improved
- **Live 3D VATSIM & XPLM 3.0 Plugin Traffic Rendering (`xpl-app`)**:
  - Projected all live `VatsimPilot` aircraft within 40 NM (with 32-bit PBH attitude & nav lights) and all active `XPLM 3.0` plugin 3D object instances (`xPilot` / `Swift` / `BetterPushback`) directly into the 3D scene.
- **Smooth 6-DOF Quick-Look Cockpit Camera & Compact Flight Strip HUD (`xpl-app`)**:
  - Added smooth ease-out 6-DOF interpolation (`dx, dy, dz, yaw, pitch`) for `Ctrl+Numpad 0..9` / `Numpad 0..9` Quick-Look views.
  - Added sleek bottom **Flight Strip HUD** (`IAS | ALT | HDG | VS | THR | FLP | GEAR | BRK | AP | ATC | VATSIM`), toggleable via `Shift+W`.

## [3.8.0] - 2026-12-06 (Playability Polish, Instant Flight Scenarios, Website & README Refresh)

### Added & Improved
- **Instant 1-Click Flight Scenarios (`xpl-app`)**:
  - Added **Final ILS (3 NM)** (spawns airborne on 3° glideslope aligned with active runway, gear down, flaps 50%) and **Cruise 5,000 ft** instant presets right in the Launcher Location card alongside **Active RWY**.
- **True Simulation Pause (`P`) & Landing Rate (FPM) Grades (`xpl-app`)**:
  - `P` now cleanly pauses/resumes flight physics with a sleek `⏸ PAUSED` banner (`Shift+P` toggles 60-second Flight Replay).
  - Every touchdown displays a 5.5-second **Landing Rate Grade Banner** (`BUTTER LANDING!`, `SMOOTH`, `FIRM`, `HARD` with exact `fpm`).
- **Updated GitHub Pages Website (`docs/index.html`) & `README.md`**:
  - Refreshed hero telemetry, 10-crate architecture summary, `v1.0 → v3.8` roadmap, 1:1 X-Plane keyboard controls table, and Feature Parity Matrix (**78/78 workspace tests passing**).

## [3.7.0] - 2026-12-06 (XPLM 3.0 SDK for Mods, XLua Arrays & 1:1 Flight-Envelope Validation)

### Added & Improved
- **Expanded XPLM 3.0 C-ABI SDK (`xpl-xplm/src/lib.rs`)**:
  - Exported `XPLMGetDatad`/`SetDatad`, `XPLMGetDatavf`/`SetDatavf`, `XPLMGetDatavi`/`SetDatavi`, `XPLMGetDataRefTypes`, `XPLMCanWriteDataRef`, `XPLMCommandBegin`/`End`/`CreateCommand`, `XPLMDebugString`, `XPLMGetMyID`, `XPLMCountPlugins`.
  - Added **XPLM 3.0 Object Instancing** (`XPLMLoadObject`, `XPLMCreateInstance`, `XPLMInstanceSetPosition`, `XPLMDestroyInstance`, `list_plugin_instances`) required by **xPilot / Swift / BetterPushback** (+1 test `xplm3_arrays_commands_and_instancing_c_abi`).
- **Enhanced XLua Engine (`xpl-xplm/src/xlua.rs`)**:
  - Added indexed DataRef array reads/writes (`dr[0]`, `dr[1]`) and nested script helper function calls (`helper()`).
- **1:1 Flight-Envelope Regression Suite (`xpl-fdm`)**:
  - Added `cessna_172_and_b738_performance_envelope_1to1` verifying realistic Cessna 172SP takeoff/climb envelope (**78/78 workspace tests passing**).

## [3.6.0] - 2026-12-06 (Native VATSIM / FSD Online Network Client)

### Added & Improved
- **Pure-Rust VATSIM / IVAO FSD TCP Protocol Client (`xpl-net/src/vatsim.rs`)**:
  - Implemented non-blocking FSD TCP client (`VatsimClient`) with `#AP` login, `@N`/`@S`/`@Y` pilot position packets, exact 32-bit FSD **PBH** (Pitch/Bank/Heading/On-Ground) bitfield codec, `$FP` flight plan filing, `#TM` COM1 radio text chat, `$AX` METAR queries, and `%` ATC controller tracking (+1 test `vatsim_fsd_pbh_and_packet_roundtrip`).
- **VATSIM / FSD Online Network UI (`xpl-app`)**:
  - Added **Plugins → VATSIM / FSD Online Network...** dialog with Server/CID/Callsign/ICAO, Mode C, IDENT, Flight Plan filing, live COM1 text radio, and nearby online pilot & ATC counts (**76/76 workspace tests passing**).

## [3.5.0] - 2026-12-06 (openOMSI + X-Plane 11 Flight Configuration UI & 1:1 Controls)

### Added & Improved
- **Modern 4-Card Flight Configuration Launcher (openOMSI + X-Plane 11 Style) (`xpl-app`, `xpl-config`)**:
  - Redesigned dark aviation theme (`#0c1421` slate, rounded cards, `#22a7f0` cyan accent) with **1. Aircraft** (search filter, liveries, Cold & Dark toggle), **2. Location** (ICAO + Runway/Gate picker), **3. Weather & Time** (CAVOK/Scattered/Rain/Storm presets), and **4. Mods & Scenery** (live `scenery_packs.ini` toggles persisted via `save_scenery_packs`).
  - Added X-Plane 11 **Auto-Hiding Top Menu Bar** (reveals on top-edge hover).
- **1:1 X-Plane Keyboard, Camera & Persistent Quick-Look Controls (`xpl-app`, `xpl-config`)**:
  - Added `F1`/`F2` Throttle, `F5`/`F6` Mixture, `[`/`]` Pitch Trim, `Shift+/` Thrust Reversers, `Shift+9/4/8/5` (3D Cockpit / Circle / Chase / Airport Tower View), `Enter` ATC/Radio, `Ctrl+Numpad 0..9` save custom Quick-Look views to `openxplane.toml` + `Numpad 0..9` recall, and **Settings → Keyboard Reference (1:1 X-Plane)** (+1 test `quick_look_and_scenery_packs_roundtrip` — **75/75 workspace tests passing**).

## [3.4.0] - 2026-12-06 (Animated Water Waves, 3D Particle FX & Equipment Failures Manager)

### Added & Improved
- **2-Octave Animated Puget Sound Water Waves & Sun Glitter (`xpl-render/src/shader.wgsl`)**:
  - Upgraded coastal water shading with 2-octave traveling wave normal perturbation, enhanced Fresnel sky reflection (`0.08..0.72`), and high-gloss sun glitter (`pow(ndoth, 140.0)`).
- **3D Billboard Particle System (`xpl-render/src/lib.rs`, `xpl-app`)**:
  - Added `ParticleSystem` (up to 256 expanding, fading camera-facing billboards) driving runway touchdown tire smoke puffs, FL280+ jet contrails (OAT < -35°C), and high-AoA/G-load wingtip condensation vortices (+1 test `particle_system_spawn_decay_and_bounds`).
- **Expanded Equipment Failures Manager (`xpl-app`)**:
  - Upgraded **Equipment Failures** dialog with independent per-engine (`ENG 1..N Fail`) switches, Cabin Pressurization / Packs Failure, Pitot Blocked, Flap Jam, Electrical Bus Failure, and one-click **Fix All Systems** (**74/74 workspace tests passing**).

## [3.3.0] - 2026-12-06 (FMS VNAV, ForeFlight/X-Plane UDP & Per-Tank Weight & Balance)

### Added & Improved
- **FMS VNAV & Top-of-Descent (T/D) Guidance (`xpl-fdm/src/fms.rs`, `lib.rs`)**:
  - Added `VnavGuidance` & `FmsRoute::compute_vnav_guidance` computing 3° Top-of-Descent distance (`dist_to_tod_nm`) and required vertical speed (`required_vs_fpm`), wired to Autopilot **VNAV** mode (+1 test `fms_vnav_top_of_descent_guidance`).
- **Full X-Plane UDP (`DREF`/`CMND`) & ForeFlight EFB Broadcast (`xpl-net`)**:
  - Added `encode/decode_xplane_dref_packet` (509-byte `DREF\0`), `encode/decode_xplane_cmnd_packet` (`CMND\0`), and ForeFlight / SkyDemon / Little Navmap `XGPSOpenXPlane` & `XATTOpenXPlane` encoders (+1 test `xplane_udp_dref_cmnd_and_foreflight_broadcast`).
- **Per-Tank Weight & Balance / Fuel CG Envelope UI (`xpl-app`)**:
  - Upgraded **Weight & Balance / Fuel** dialog with per-tank (`Tank 1..N L/R/CTR`) sliders, live `CG (X, Z)` readout, and `[OVERWEIGHT]` MTOW warning (**73/73 workspace tests passing**).

## [3.2.0] - 2026-12-06 (3D ATC Taxi-Route Ribbon, Dynamic Windsocks & Avionic Audio Hooks)

### Added & Improved
- **Glowing Green 3D ATC Taxi-Route Guidance Ribbon (`xpl-render`, `xpl-app`)**:
  - Added `SceneRenderer::set_active_taxi_route(&[Vec3])` rendering a live glowing green 3D guidance ribbon along A\* `apt.dat` taxiway nodes whenever ATC issues `Taxi Out (A*)` or `Taxi Gate (A*)` (1:1 X-Plane `Show Taxi Route`), automatically cleared upon Takeoff clearance.
- **Dynamic Wind-Oriented 3D Windsocks (`xpl-render`, `xpl-app`)**:
  - Added `SceneRenderer::update_windsocks(wind_from_deg, wind_speed_mps)` dynamically rotating and inflating/drooping all `apt.dat` airport windsocks with live weather changes.
- **Live Avionic Audio & Telemetry Hooks (`xpl-app`)**:
  - Wired `play_overspeed_clacker()` on `Vne`/`Mmo` overspeed, `play_gpws_beep()` + `"WINDSHEAR! WINDSHEAR!"` alert on microburst wind shear, `play_ap_disconnect()` on AP Master disengage, plus `Brake Temp °C`, `CG (X, Z)`, and **Microburst / Shear** slider in UI (**71/71 workspace tests passing**).

## [3.1.0] - 2026-12-06 (Deep 1:1 Fidelity — True `.acf` Geometry & Physics)

### Added & Improved
- **True `.acf` Per-Engine 3D Coordinates, Prop Geometry, Wing Twist & V-Speeds (`xpl-formats/src/acf.rs`)**:
  - Parsed real `_part/{0..7}/_part_{x,y,z}` 3D engine mounting positions (e.g. B747-400 outer `±69.1 ft` vs inner `±39.1 ft`), `_part/{i}/_part_rad`, `_prop/{i}/_prop_dir`, `_prop/{i}/_num_blades`, per-element spanwise wing washout `_wing/{idx}/_incid_el/{e}`, multi-tank `AcfFuelTank`, and real `Vne`/`Vfe`/`Vso`/`Mmo` airframe limits (+1 test `parse_real_acf_engines_tanks_twist_and_vspeeds`).
- **Deep 1:1 Flight Physics (`xpl-fdm/src/lib.rs`)**:
  - Real 3D engine lever-arm yaw, underslung thrust-line pitch moment, and counter-rotating propeller torque cancellation (`outer_vs_inner_engine_failure_lever_arm`).
  - Multi-tank `FuelTankState` selective burn (`Left`/`Right`/`Both`) with lateral `cg_shift_x_m` wing-imbalance roll torque (`fuel_tank_imbalance_lateral_cg_roll`).
  - Carbon/steel wheel brake thermal heating (`brake_temp_c`), thermal brake fade above 500°C, and convective airflow cooling (`brake_thermal_heating_fade_and_cooling`).
  - Airframe `Vne`/`Mmo` overspeed warning + buffet, `Vfe` flap overspeed jam, and low-altitude convective microburst / wind-shear downdraft (`overspeed_vne_clacker_and_microburst_windshear` — **71/71 workspace tests passing**).

## [3.0.0] - 2026-12-06 (Phase 7 of 1:1 Master Plan — Complete 1:1 Parity Milestone)

### Added & Improved
- **`apt.dat` v1000 ATC Taxi-Network Parser (`1201`/`1202`) & A\* Shortest-Path Routing (`xpl-formats`, `xpl-world`)**:
  - Parsed real `1201` taxi nodes and `1202` directed/bidirectional edges (544 records at KSEA, 193,278 worldwide) into `Airport::taxi_nodes` & `Airport::taxi_edges`.
  - Implemented `Airport::nearest_taxi_node` and A\* `Airport::find_taxi_route` returning ordered waypoints and unique taxiway names (`via A, B, Q`) + `RunwayScene::compute_taxi_route_local` and new unit test `parse_real_ksea_apt_dat_taxi_network_and_astar`.
- **Full ATC Lifecycle State Machine & Ground-Taxiing 3D AI Traffic (`xpl-fdm/src/atc.rs`, `fms.rs`, `xpl-app`)**:
  - Added `AtcController` & `AtcPhase` (`ClearanceDelivery` → `GroundTaxiOut` → `TowerClearedTakeoff` → `Departure` → `ApproachVectors` → `TowerClearedLand` → `GroundTaxiIn`) wired into **Radio Stack / ATC / ILS** with real A\* taxiway clearances + new test `atc_state_machine_full_flight_lifecycle`.
  - Upgraded `AiTrafficSystem` with `assign_ground_taxi_route` so AI aircraft physically taxi along real `apt.dat` airport taxiways (**66/66 workspace tests passing**).

## [2.9.0] - 2026-12-06 (Phase 6 of 1:1 Master Plan)

### Added & Improved
- **Multi-Channel 3D Spatial Audio Engine (`xpl-audio`)**:
  - Added 3 procedural looping channels (`wind_sink`, `rain_sink`, `roll_sink`) alongside `.wav` engine/prop loops, driven by `SpatialAudioParams` (airspeed, gear/flaps drag, precipitation, ground speed, reverse thrust, exterior distance attenuation, cockpit enclosure damping, and Doppler pitch shift).
  - Added cockpit avionic audio cues: `play_switch_click()`, `play_ap_disconnect()`, `play_overspeed_clacker()` + new test `audio_spatial_doppler_and_multichannel_mixing`.
- **Native USB HID Joystick / HOTAS Support (`xpl-app/src/joystick.rs`, `xpl-config`)**:
  - Added zero-dependency macOS `IOKit.framework` (`IOHIDManager`) USB HID flight controller discovery and live axis polling (Roll, Pitch, Yaw, Throttle).
  - Added `JoystickConfig` (`deadzone`, exponential `response_curve`, `invert_pitch`, `invert_throttle`) persisted in `openxplane.toml` + **Settings → Joystick & Equipment...** UI dialog + new test `joystick_curve_and_profile_roundtrip` (**64/64 workspace tests passing**).

## [2.8.0] - 2026-12-06 (Phase 5 of 1:1 Master Plan)

### Added & Improved
- **1:1 Independent Per-Engine Physics `[0..7]` (`xpl-fdm`)**:
  - Added `EngineState` per engine (`index`, `pos_body_m`, `n1_pct`, `n2_pct`, `egt_c`, `ff_kg_s`, `oil_press_psi`, `oil_temp_c`, `prop_rpm`, `feathered`, `failed`, `thrust_n`) with true 3D lever-arm asymmetric yaw & roll moments (`pos_body_m × thrust_vec`) and independent per-engine DataRefs (`ENGN_N1_[0..7]`, `ENGN_N2_[0..7]`, `ENGN_EGT_c[0..7]`, `ENGN_FF_[0..7]`, `ENGN_oil_press_psi[0..7]`, `ENGN_running[0..7]`).
- **1:1 Blade-Element Propeller Model (`xpl-fdm`)**:
  - Added advance-ratio $J$ efficiency curve $\eta(J)$, P-factor asymmetric yaw at positive AoA, reactive torque roll & gyroscopic precession, and windmilling drag reduction on feathering.
- **Cabin Pressurization, Packs/Bleed & Hypoxia Physiology (`xpl-fdm`, `xpl-app`)**:
  - Added `PressurizationState` (`cabin_alt_ft`, `cabin_vs_fpm`, `diff_psi` capped at 8.6 PSI relief valve, `hypoxia_ratio` above 12,500 ft) + live `blackout_ratio` tunnel-vision vignette overlay for hypoxia / high-G loads and per-engine + pressurization UI in **Aircraft Systems**.
- **Per-Element Wieselsberger Ground Effect & Progressive Oleo-Pneumatic Struts (`xpl-fdm`)**:
  - Upgraded each wing element to compute its own height above ground and landing gear struts to progressive nonlinear oleo stiffness with asymmetric rebound damping (+3 new unit tests — **62/62 workspace tests passing**).

## [2.7.0] - 2026-12-06 (Phase 4 of 1:1 Master Plan)

### Added & Improved
- **Embedded Pure-Rust XLua Script Engine (`xpl-xplm/src/xlua.rs`)**:
  - Added zero-dependency pure-Rust `XluaRuntime` executing real aircraft `plugins/xlua/scripts/**/*.lua` scripts (`find_dataref`, `create_dataref`, `create_command`, `replace_command`, `flight_start`, `before_physics`, `after_physics`, `if/elseif/else/end`, `math.*`, `SIM_PERIOD`).
  - Verified against real Zibo Boeing 737-800X XLua scripts (**12 scripts, >1,000 DataRefs, 487 Commands**) with 2 new unit tests (`xlua_runtime_executes_dataref_logic_and_commands` and `xlua_runtime_loads_real_zibo_scripts_safely` — **59/59 workspace tests passing**).
- **Safe Native `.xpl` Plugin Inspector & Live `Plugin Admin` UI (`xpl-xplm`, `xpl-app`)**:
  - Added `inspect_plugin_binary` & `inspect_xpl_plugins` checking Mach-O (`arm64` / `x86_64` / `i386` / Universal), Linux ELF, and Windows PE headers safely without crashing on architecture mismatches.
  - Wired `XluaRuntime::tick(dt)` into the main simulation loop, `XluaRuntime::invoke_command(...)` into 3D cockpit `Obj8Manipulator::Command` clicks, and live XLua + `.xpl` compatibility status into `Plugin Admin (XPLM 2.10)`.

## [2.6.0] - 2026-12-06 (Phase 3 of 1:1 Master Plan)

### Added & Improved
- **Live Vector Glass Avionics (PFD / ND / FMC CDU) & Live `Panel_LIT` Dimming (`xpl-render/src/panel.rs`)**:
  - Upgraded `AnimRole::EfisHorizon` (PFD) with live magenta Flight Director crossbars (`flight_director_pitch_deg` / `flight_director_roll_deg`), live ILS Localizer & Glideslope deviation scales + diamonds (`nav1_hdef_dot` / `nav1_vdef_dot`), and live IAS/ALT digital readouts.
  - Upgraded `AnimRole::EfisHsi` (ND) with a live rotating magenta HDG bug (`heading_dial_deg_mag_pilot`).
  - Upgraded `AnimRole::FmsCdu` (B747-400 3D FMC CDU) with live real-time `IAS`, `ALT`, `N1`, `N2`, and `EGT` telemetry lines.
  - Added live `instrument_brightness_ratio` dimming on `Panel_LIT` for plugin-preview study-level glass cockpits (Zibo 737-800X) + new unit test `live_vector_efis_pfd_nd_fmc_render` (**57/57 workspace tests passing**).
- **Live EFIS / ILS / Flight Director DataRef Publishing (`xpl-fdm`)**:
  - Published `nav1_hdef_dot`, `nav1_vdef_dot`, `heading_dial_deg_mag_pilot`, `altitude_dial_ft`, `flight_director_pitch_deg`, and `flight_director_roll_deg` every physics frame.

## [2.5.0] - 2026-12-06 (Phase 2 of 1:1 Master Plan)

### Added & Improved
- **X-Plane 10 `Resources/bitmaps/world/lites/lights.txt` Parser (`xpl-formats`)**:
  - Added `LightsCatalog` & `LightSpec` (`crates/xpl-formats/src/lights.rs`) parsing `A 850 LIGHT_SPECS` (`BILLBOARD_HW`, `BILLBOARD_SW`, `SPILL_HW_DIR`, `SPILL_HW_FLA`, etc.) with new test `parse_real_xplane_lights_txt` (**56/56 workspace tests passing**).
- **2-Cascade Shadow Maps (CSM) (`xpl-render`, `shader.wgsl`)**:
  - Added Cascade 1 (`t_shadow_far`, `2048×2048`, `±320 m` around the aircraft/airport) alongside Cascade 0 (`t_shadow`, `4096×4096`, `±5.5 m` cockpit / `±48 m` aircraft) so cockpit/aircraft shadows and far airport building/tree shadows render simultaneously with seamless fallback.
- **Rotating Civil Airport Green/White Beacon, Windshield Rain & Thunderstorm Lightning (`xpl-render`, `xpl-app`)**:
  - Added rotating green/white HDR beacon glow on top of every `apt.dat` beacon tower at night.
  - Added `weather_fx` uniform driving animated raindrop streaks on translucent cockpit glass, thunderstorm lightning flashes during heavy precipitation (`> 0.65`), and live windshield wiper angle animation (`sim/flightmodel2/misc/wiper_angle_deg[0]`).

## [2.4.0] - 2026-12-06 (Phase 1 of 1:1 Master Plan)

### Added & Improved
- **Full `apt.dat` v1000 Markings, Signs, Windsocks & Beacons (`xpl-formats`, `xpl-world`, `xpl-render`)**:
  - Parsed `120` painted linear features (yellow taxiway centerlines, hold-short lines, white apron stripes), `20` taxiway guidance signs, `19` windsocks, and `18` rotating airport beacons in `xpl-formats/src/apt_dat.rs` (new test `parse_real_ksea_apt_dat_v1000_markings_and_signs` — **55/55 workspace tests passing**).
  - Projected all features into `RunwayScene` (`xpl-world`) and rendered yellow painted taxiway centerlines, red/yellow 3D taxiway guidance signs, orange 3D windsocks, and airport beacon towers across KSEA (`xpl-render`).
- **Multi-Biome DSF Terrain Splatting (`xpl-render/src/shader.wgsl`)**:
  - Added altitude & slope-aware terrain blending from lowland Pacific Northwest grass/forest to rocky Cascade slopes and snow-capped alpine peaks above 1,350 m.

## [2.3.0] - 2026-12-06

### Added & Improved
- **1:1 KSEA Scenery `.obj` Textures (`.dds` ↔ `.png` Fallback + `TEXTURE_LIT`) (`xpl-render`)**:
  - Updated `load_scenery` to resolve scenery `.obj` textures and night `TEXTURE_LIT` maps via `find_texture_with_ext_fallback`, restoring full textures on KSEA ramp trucks, buildings, and airport equipment plus realistic metallic-slate jetways.
- **Full Runway Markings & Anti-Tiling Ground Detail (`xpl-render`, `shader.wgsl`)**:
  - Added painted runway side edge stripes, 1000-ft Aiming Point blocks, and Touchdown Zone bars in `append_runway_geometry`.
  - Added multi-scale macro variation in `shader.wgsl` for horizontal ground/grass/concrete surfaces, eliminating repetitive terrain tiling.
- **Differential Toe Brakes (`,` / `.`) & Live Cold & Dark / Autobrake UI (`xpl-fdm`, `xpl-app`)**:
  - Added independent `left_brake` / `right_brake` in `FlightControls` (bound to `,` and `.` keys) with asymmetric landing-gear braking torque (`differential_toe_brakes_taxi_pivot` test — **54/54 workspace tests passing**).
  - Exposed live **Cold & Dark**, **Auto-Start**, **Autobrake (`OFF / RTO / 1 / 2 / 3 / MAX`)**, **Auto-Spoilers Armed**, **Left Engine Fail ($V_{\text{mc}}$)**, and **`N2%` / `EGT °C`** telemetry in the `Aircraft Systems` UI window.

## [2.2.0] - 2026-12-06

### Added & Fixed
- **Clean 1:1 KSEA Horizon (Fixed `fence.fac` Perimeter Wall Bug) (`xpl-render`)**:
  - Filtered out airport perimeter `fence.fac` / `wall` / `barrier` / giant non-building `.fac` rings (`perimeter > 900 m` or `param < 4`) that were previously extruded to 8 m with apartment-building textures around the entire airport perimeter — revealing real KSEA trees, hills, and downtown Seattle skyline.
- **Native OBJ8 `LIGHT_NAMED` & `LIGHT_CUSTOM` Parsing + HDR Glow Rendering (`xpl-formats`, `xpl-render`)**:
  - Parsed `LIGHT_NAMED` (`airplane_nav_left`, `airplane_nav_right`, `airplane_nav_tail`, `airplane_beacon`, `airplane_strobe`, `airplane_landing`) and `LIGHT_CUSTOM` directly from aircraft `.obj` files with full `ANIM_*` transform evaluation (`Obj8Model::evaluate_lights`, new test `parse_obj8_named_and_custom_lights`) and rendered them through the `hdr_glow_pipeline` at exact authored 3D coordinates.
- **1:1 `Show Instrument Click Regions` (`xpl-render`, `xpl-app`)**:
  - Added `SceneRenderer::collect_click_region_lines` and the `View -> Show Instrument Click Regions` toggle drawing X-Plane green 3D bounding wireframes over every clickable cockpit manipulator.
- **Cold & Dark Turbine Start Sequence (`N2`, `EGT`, APU, Starter) (`xpl-fdm`)**:
  - Added `FlightState::n2_pct` and `egt_c` with realistic starter/APU `N2` motoring (`>= 18%`), fuel-introduction lightoff, EGT rise, and `N2_percent[0]` / `EGT_deg_C[0]` DataRef publishing (`cold_and_dark_apu_starter_n2_egt_lightoff` test — **53/53 workspace tests passing**).

## [2.1.0] - 2026-12-06

### Added & Improved
- **HDR Additive Billboard Light Halos (`xpl-render`)**:
  - Added dedicated `hdr_glow_pipeline` (`fs_glow` with white-hot core + radial Gaussian halo, additive `SrcAlpha + One` blending) automatically converting all runway edge/centerline lights, PAPI, blue taxiway lights, green threshold lights, and aircraft nav/beacon/strobe lights into glowing HDR light sprites instead of wireframe asterisks.
- **Pinpoint Anti-Aliased Night Starfield (`xpl-render/src/shader.wgsl`)**:
  - Upgraded `fs_sky` stars to circular sub-pixel anti-aliased pinpoints, eliminating blocky star pixels in night/dusk skies.
- **1:1 X-Plane `.wav` Audio Fallback & Test (`xpl-audio`)**:
  - Added automatic fallback from aircraft `sounds/engine/*.wav` to global `Resources/sounds/engine/*.wav`, verified by `load_real_xplane_wav_engine_sample`.
- **1:1 Quick-Look Cockpit Camera Presets (`Numpad 0/1/2/4/6/8`) (`xpl-app`)**:
  - Added instant X-Plane Quick-Look presets for Captain view, Instruments/FMC, Throttle Quadrant/Pedestal, Overhead Panel, and Left/Right Wing views.
- **Final 1:1 Flight Physics Layer (`xpl-fdm`)**:
  - Added **Dynamic Fuel-Burn CG Shift** (`cg_shift_z_m`), **3D Fuselage Body Sideslip Aerodynamics** (lateral side-force & weathervane yaw stability), and **Single-Engine Propeller Gyroscopic Precession** ($\vec{\omega} \times \vec{L}_{\text{prop}}$), verified by `fuselage_sideslip_cg_shift_and_prop_gyro_precession` (**51/51 workspace tests passing**).

## [2.0.0] - 2026-12-06

### Added & Improved
- **1:1 X-Plane Cockpit Hover Cursors & Full Button/Knob Interaction (`xpl-formats`, `xpl-app`)**:
  - Added `Obj8Manipulator::cursor_name()` and mapped all X-Plane `ATTR_manip_*` cursors (`hand`, `button`, `up_down`, `left_right`, `four_arrows`, `rotate_*`) to native OS cursors (`PointingHand`, `ResizeVertical`, `ResizeHorizontal`, `AllScroll`, `Grab` / `Grabbing`).
  - Fixed Retina/HiDPI floating tooltip coordinates, wired `Obj8Manipulator::Command` clicks and `Push` button release (`v_up`), and added `MouseWheel` scrolling for cockpit knobs & switches.
- **4 Real-Time Dynamic Point Lights (`xpl-render`)**:
  - Expanded `CameraUniform` with 4 live world-space point lights: adjustable **Cockpit Dome / Glareshield Floodlight**, **Port Red Nav**, **Starboard Green Nav**, and **Flashing Anti-Collision Beacon / Strobe**, illuminating cockpit interiors, wings, fuselages, and runway tarmac at night.
- **16-Tap Rotated Poisson-Disk PCF Shadows, Normal-Offset Bias & Ground Contact AO (`xpl-render`)**:
  - Replaced box-grid PCF with per-pixel rotated 16-tap Poisson Disk PCF + world-space normal-offset bias (eliminating shadow banding and acne in cockpits) plus soft Ground Contact Shadow AO beneath aircraft fuselages and landing gear.
  - Added PBR Clearcoat highlights and enhanced water reflections.
- **1:1 Flight Physics (`xpl-fdm`)**:
  - **Wet/Icy Runway Friction & Anti-Skid ABS** (precipitation + freezing OAT dynamically reduce tire grip).
  - **Single-Engine Failure ($V_{\text{mc}}$) Asymmetric Yaw & Roll Coupling** (`FailureState::engine_fail_left`).
  - **Leading-Edge Slats** (raising jet stall AoA from `16.5°` to `21.0°`) and **Transonic Mach Tuck & Overspeed Buffet** (`Mach > 0.82`), verified by new unit test `wet_runway_engine_out_vmc_and_mach_tuck` (**49/49 workspace tests passing**).

## [1.9.0] - 2026-12-04

### Added & Improved
- **Visible 3D Boeing 737-800X Yokes + `Y` Key Toggle (`xpl-xplm`, `xpl-app`)**:
  - Initialized `sim/graphics/view/hide_yoke = 1.0` in `discover_aircraft_xlua_scripts` (`738_cockpit_yokes.obj` uses `ANIM_hide 0.0 0.5` / `ANIM_show 0.5 1.0`), revealing both Captain & First Officer 3D Boeing 737-800X yokes with checklist clipboards and PBR normal maps.
  - Added the X-Plane standard **`Y`** hotkey in `xpl-app` to toggle 3D yoke visibility live in the cockpit.
- **4096×4096 Dynamic Shadow Frustum & 16-Tap PCF Cockpit Shadows (`xpl-render`)**:
  - Upgraded the directional sun shadow map from `2048×2048` to **`4096×4096`** with adaptive frustum tightening: `±5.5 m` around the pilot camera inside 3D cockpits (`~2.7 mm/texel`!), `±48 m` on close exterior views (`~2.3 cm/texel`), and `±220 m` for far scenery.
  - Upgraded `sample_shadow_pcf` in `shader.wgsl` to **4×4 (16-tap) PCF** with deeper shadow contrast (`mix(0.32, 1.0, pcf)`), casting crisp glareshield, windshield pillar, and wing/engine shadows.
- **PBR Fresnel Sky Reflections & Hemisphere AO (`xpl-render/src/shader.wgsl`)**:
  - Added Schlick Fresnel sky reflections (`mix(0.03, 0.32, pow(1 - N·V, 4)) * gloss`) and subtle hemisphere ambient occlusion (`mix(0.76, 1.0, hemi)`) for metallic cockpit bezels, yokes, and glossy fuselages.
- **1:1 Flight Physics Refinements (`xpl-fdm`)**:
  - **Propwash / Slipstream & Propeller Torque Roll**: Added propeller-induced slipstream velocity over inner wing/tail blade elements plus single-engine reactive torque roll & P-factor yaw.
  - **Stall Buffet & Asymmetric Wing-Drop**: Added high-AoA (`> 16.5°`) aerodynamic pitch/roll buffet and wing-drop tendency in flight.
  - **Airliner `AutobrakeMode` (`Off / Rto / Level1 / Level2 / Level3 / Max`) & Touchdown Auto-Spoilers**: Automatically deploys speedbrakes and applies selected autobrake deceleration on touchdown rollout (`airliner_autobrake_and_stall_buffet_physics` test — **48/48 workspace tests passing**).

## [1.8.0] - 2026-12-04

### Added & Improved
- **4× Hardware MSAA Anti-Aliasing (`xpl-render/src/lib.rs`)**:
  - Enabled `MSAA_SAMPLES = 4` across `sky_pipeline`, `opaque_pipeline`, `alpha_pipeline`, `line_pipeline`, and `depth_view` with automatic `msaa_view` → `output_view` resolve on both interactive windows and headless Metal GPU captures — eliminating aliasing on cockpit bezels, switches, MCP knobs, overhead panels, and yokes.
- **True Night Cockpit Atmosphere & Warm Amber Glareshield Floodlight (`xpl-render/src/shader.wgsl`)**:
  - Lowered night ambient floor (`0.045`) and added a soft warm amber cockpit floodlight around the pilot camera at night so backlit instruments (`*_LIT`), CRT displays, and glareshield controls glow naturally against deep cockpit shadows.
- **Distance-Scaled Compact Runway Lights (`xpl-render/src/lib.rs`) & Wide Zibo 737 Flight Deck Framing (`xpl-app/src/main.rs`)**:
  - Scaled close-up runway/taxiway light markers cleanly by distance from the aircraft and framed the Zibo 737-800X cockpit to showcase the EFB tablet, throttle quadrant, overhead panel, and all 6 glass displays.

## [1.7.0] - 2026-12-04

### Added & Fixed
- **100% 1:1 Zibo Boeing 737-800X Flight Deck — Day & Night (`xpl-render/src/panel.rs`, `xpl-app/src/main.rs`)**:
  - Added plugin-driven study-level airliner canvas mode (`use_plugin_preview` when `> 2,000` conditional instruments and local `Panel_Preview.png` is present): renders **all 6 glass displays** (Captain/FO PFD with blue/brown horizon & speed/alt tapes, Captain/FO ND with compass arc/range rings/waypoints, Upper EICAS with dual N1/EGT circular dials & fuel gauges), **Standby ISIS**, **Dual Boeing Clocks**, **MCP windows**, **FMC CDUs**, and **EFB Tablet** with zero `NO` failure flags and dedicated `Panel_LIT` night emissive glow!
  - Added new GPU capture **`zibo_737_cockpit_night.png`** (Zibo 737-800X glowing night flight deck lined up on lit KSEA Runway 16L with blue taxiway lights & PAPI).
- **Restored Boeing 747-400 Upper EICAS 4-Engine Bars (`xpl-render/src/panel.rs`)**:
  - Added `show_condition_passes` treating unnamed `.acf` `SHOW_*` array indices (`[0]`, `[3]`) as visible by default (`unnamed_show_condition_does_not_hide_b747_eicas` test — **47/47 workspace tests passing**).

## [1.6.0] - 2026-12-04

### Added
- **Real X-Plane Generic Instrument Engine (`gen_LED` Glyph-Sheet Slicer & `gen_needle` `KEY_FRAME` Rotator) (`xpl-formats`, `xpl-render`)**:
  - Parsed `DIGITS`, `DECIMALS`, and `KEY_FRAME <val> <angle>` tables directly from `.acf` `PANEL_3D` / `PANEL_2D` sections into `AcfPanelInstrument`.
  - Implemented `blit_led_glyphs` (`AnimRole::GenLed`) to slice individual live digit glyphs directly from each aircraft's original `-1.png` font strip (0..9, `-`, `.`) rather than skipping `gen_LED` or blitting raw character strips (`gen_led_glyph_slicer_and_keyframe_interp` test — **46/46 workspace tests passing**).
  - Implemented `interp_keyframes` (`AnimRole::GenNeedle`) for keyframe-interpolated rotating generic needles (enabling **369 live animated instruments** in Zibo Boeing 737-800X).
- **Zibo 737-800X Cockpit Polish (`xpl-render/src/lib.rs`, `xpl-render/src/panel.rs`)**:
  - Hid interior `cockpit_pilots` / `jdcopilot` meshes so no disembodied FO hand intrudes into the captain's cockpit view.
  - Expanded failure-flag filtering (`no_*`, `warn_red`, `inop`, `red_x`) and powered-on avionics DataRef baselines (`EGT`, `N1`, `N2`, `FF`, `HYD`, `OIL`, `TAT`).

## [1.5.0] - 2026-12-04

### Added & Fixed
- **Conditional Panel Visibility (`SHOW_EQUAL`, `SHOW_NOT_EQUAL`, `SHOW_LESS`, `SHOW_GREATER`) (`xpl-formats`, `xpl-render`)**:
  - Parsed all `.acf` `SHOW_*` conditions into `AcfPanelInstrument::show_conditions` (`PanelShowCondition` / `PanelShowOp`, new test `parse_zibo_panel_show_conditions` — **45/45 workspace tests passing**).
  - Evaluated conditional visibility against powered-on avionics baselines in `DynamicCockpitPanel::load`, filtering out ~2,000 inactive Zibo 737-800X failure flags and mutually exclusive EFIS mode layers.
- **Stowed Zibo 737 HUD Visibility (`xpl-xplm`)**:
  - Pre-initialized `laminar/B738/hud_disable`, `hud_displ_disable`, `hud_displ_vr_disable`, and `HUD/HUD_stow` in `discover_aircraft_xlua_scripts` so stowed HUD projection quads (`ANIM_hide`) no longer float in the forward windshield.
- **X-Plane `.dds` ↔ `.png` Livery Texture Fallback (`xpl-render/src/lib.rs`)**:
  - Added `find_texture_with_ext_fallback` across `livery/objects` → `livery` → `objects` → `aircraft_dir` so Zibo 737-800X liveries (e.g. **Royal Dutch Airlines KLM PH-BXW**) render in full blue livery with CFM56 engine cowling logos.
- **ACES Filmic Tone Mapping (`xpl-render/src/shader.wgsl`)**:
  - Added soft ACES Filmic tone mapping in `fs_main` for authentic X-Plane 10/11 cockpit charcoal depth and glare-free exterior highlights.

## [1.4.0] - 2026-12-04

### Added
- **Study-Level Zibo Boeing 737-800X (XP11 `1100 Version`) Launch & Compatibility (`xpl-formats`, `xpl-xplm`, `xpl-render`, `xpl-fdm`)**:
  - Boots and renders the full 76-part Zibo Boeing 737-800X (`b738.acf`, 18 `TWS B738X *.afl` airfoils, `2048×2048 Panel.png`, 3D flight deck & KLM livery) directly on Metal `wgpu` (`zibo_737_ksea.png` & `zibo_737_cockpit.png`).
  - Added X-Plane 11 / Zibo 737 manipulators (`ATTR_manip_drag_rotate`, `ATTR_manip_command_knob`, `ATTR_manip_command_switch_up_down`, `ATTR_manip_command_switch_left_right`, `ATTR_manip_axis_knob`) in `obj8.rs`.
  - Added **XLua DataRef/Command Bridge** (`discover_aircraft_xlua_scripts` in `xpl-xplm`): automatically discovers and registers **2,403 DataRefs** and **951 Commands** from `B738_Datarefs.txt`, `B738_Commands.txt`, and `plugins/xlua/scripts/**/*.lua` (`xlua_script_dataref_discovery_zibo_style` test).
- **1:1 Blade-Element Flight Physics (`xpl-fdm/src/lib.rs`)**:
  - Added spanwise dual-airfoil `.afl` polar interpolation (`airfoil_root` → `airfoil_tip`), horizontal-stabilizer downwash ($\varepsilon = 2 C_l / (\pi \cdot AR)$), Prandtl-Glauert compressibility & transonic wave-drag divergence ($M > 0.78$), true Wieselsberger Ground Effect ($k_{GE}(h/b)$), finite-wing induced drag, and nonlinear turbofan N1 spool dynamics (`zibo_b738x_parse_and_blade_element_takeoff` test — **44/44 workspace tests passing**).
- **Real PBR Normal Mapping (`*_NML.png`) & Specular Glossiness (`shader.wgsl`, `xpl-render`)**:
  - Bound linear `Rgba8Unorm` normal maps (`TEXTURE_NORMAL` at `binding 3 / t_normal`) with screen-space TBN perturbation (`dpdx`/`dpdy`) and alpha-channel glossiness modulation across all aircraft exteriors & 3D cockpits.
- **Bilinear 1:1 Instrument Panel Compositor (`xpl-render/src/panel.rs`)**:
  - Replaced nearest-neighbor sampling with 2×2 bilinear interpolation (`sample_bilinear`) for silky-smooth anti-aliased needles, compass cards, and horizon displays.
- **Native X-Plane 10 Dark Slate-Blue Aerospace UI (`xpl-app/src/main.rs`)**:
  - Styled all `egui` windows, panels, borders, and controls to match X-Plane 10's dark translucent aerospace theme.

## [1.3.0] - 2026-12-04

### Improved
- **True 1:1 Original X-Plane 10 Cockpit Polish (`xpl-render/src/panel.rs`, `xpl-render/src/lib.rs`)**:
  - Added exact aliases & live rendering for **Garmin GNS 430** (`rad_GPS_430` / `rad_GPS_430_screen` blue/cyan/green COM/VLOC + CDI/DTK/GS screen), **Wet Magnetic Compass** (`compass_GA`), **Digital Clock/OAT** (`ins_chrono_GA` / `ins_thermo_dig` compact green LCD `15C / 15:11`, removing the `"23456789"` raw font strip), **ADF 1** (`rad_ADF1_GA`), **Audio Panel** (`rad_audiopanel_GA` / `rad_markers_GA`), **Transponder** (`rad_transponder_GA` 4-digit spaced layout), **Autopilot** (`EFIS_hdg_disp` / `EFIS_alt_disp`), **Tail Number** (`N172SP`), **Hobbs Meter** (`6880`), **Altimeter Kollsman `29.92`**, **Turn Coordinator slip ball**, and **4 small left engine gauges** with live orange needles.
  - Fixed `COM1/NAV1` & `COM2/NAV2` radio LED alignment to the exact 2-window layout (`119.900 | 116.80`, zero bezel clipping).
  - Added live **Boeing 747-400 FMC CDU** (`rad_FMS` -> `ACT RTE 1 / KSEA - KPDX / CRZ FL320`), PFD green FMA + magenta Flight Director crossbars, and ND green compass rose arc & waypoints.
  - Softened opaque specular streaks on transparent cockpit `glass` / `windshield` textures for crystal-clear forward visibility.

## [1.2.0] - 2026-12-04

### Added
- **Dedicated `Panel_LIT` Night Cockpit Backlighting (`xpl-render/src/panel.rs`)**:
  - Separate GPU emissive texture (`lit_texture` bound to `t_lit` / `binding 2`) composited from real X-Plane 10 `*_LIT.png` sprites plus warm amber-orange analog dial backlighting (`tint_lit_sprite`) and self-illuminated CRT/LED displays, keeping surrounding metal panels dark at night.
  - Controlled live via `sim/cockpit2/switches/instrument_brightness_ratio` (with **Panel Backlight** slider in **Radio Stack / ATC**).
- **Live DataRef-Driven Radio LEDs, Garmin GNS 430 & EFIS ND Course Line (`xpl-render/src/panel.rs`, `xpl-app/src/main.rs`)**:
  - `COM1`, `NAV1`, `COM2`, `NAV2`, and `XPDR` LED displays on the 3D panel now reflect live `DataRefStore` frequencies tuned in the Radio Stack (`panel_lit_emissive_mask_and_radio_formatting` unit test — **42/42 workspace tests passing**).
  - Added live **Garmin GNS 430** moving-map/nav screen (`AnimRole::Garmin430`) and magenta FMS active course line on EFIS ND.
- **3D METAR Cloud Deck (`xpl-app/src/main.rs`)**: Multi-layer wind-drifting cloud deck driven by `WeatherState` visibility & precipitation, dynamically tinted by sun elevation (day / sunset / night).
- **New Night Cockpit GPU Captures**: Added `cockpit_night_lit.png` (Cessna 172SP warm amber backlit cockpit at night over KSEA) and `b747_cockpit_night.png` (Boeing 747-400 night glass cockpit with glowing 6 CRT monitors & `*_LIT.dds` floodlighting).

## [1.1.0] - 2026-12-04

### Added
- **1:1 Authentic X-Plane 10 Cockpit Panel Compositor (`xpl-formats`, `xpl-render`)**:
  - Parses exact `PANEL_3D_BEGIN ... PANEL_3D_END` (with automatic `PANEL_2D_BEGIN` fallback) instrument layouts directly from every `.acf` file (`AcfPanelInstrument`, `panel_uses_3d_origin`, `parse_real_panel_layouts_c172_and_b747` test — **41/41 workspace tests passing**).
  - Composites real X-Plane 10 PNG sprite layers (`base.png`, `-1.png`..`-4.png`) from `<xplane_dir>/Resources/bitmaps/cockpit/` with `<aircraft_dir>/cockpit/` and `<aircraft_dir>/cockpit_3d/` overrides directly onto `Panel.png` with automatic glyph/font-sheet filtering and live `DataRefStore` animation (ASI, Attitude Indicator, Altimeter, Turn Coordinator, DG, VSI, VOR1/VOR2 OBS, RPM, Radio LEDs, and B747-400 EFIS PFD/ND/EICAS).
- **Updated GPU Cockpit Captures**: Refreshed `cockpit_view.png`, `cockpit_inflight.png`, and `b747_cockpit_glass.png` with pixel-perfect 1:1 original X-Plane 10 instrument artwork.

## [1.0.0] - 2026-12-03

### Added
- **Stable Milestone 1.0 Release (`version = "1.0.0"` across all 10 Rust crates, 40/40 tests passing, 23 GPU PNG + 2 GIF captures)**.
- **Live EGPWS DSF Terrain Radar on Local Map (`M`)**: 16×16 real-time DSF elevation color overlay (blue water, green safe terrain, yellow caution within 1,000 ft, red terrain warning within 300 ft).
- **Flight Situations Save / Load (`.sit` Snapshots in `xpl-config`, `xpl-app`)**: Save and restore complete 6-DOF flight state (airport, position, quaternion, velocity, fuel, weather, gear, flaps) via **File → Save/Load Situation (.sit)** (`situation_snapshot_save_load_roundtrip` test).
- **Drag Chute & Aerial Refueling (`xpl-fdm`, `xpl-app`)**: High-speed fighter/Space Shuttle landing drag chute (`drag_chute_deployed`, `drag_chute_landing_deceleration` test on `F-4.acf`) and in-flight **Aerial Refueling Hookup (100% Fuel)**.
- **Final Iconic Showcases**: Added `c130_hercules_ksea.png` (Lockheed C-130 Hercules USAF) and `f4_phantom_afterburner.png` (McDonnell Douglas F-4 Phantom II twin afterburner).

## [0.8.0] - 2026-12-03

### Added
- **Autothrottle (A/T), Vertical Speed (V/S) & Mach Hold MCP (`xpl-fdm`, `xpl-app`)**: Full airliner MCP speed/Mach autothrottle and V/S hold modes (`autothrottle_speed_and_vs_hold` test on Boeing 747-400).
- **Atmospheric Wing Icing & Anti-Ice Physics (`xpl-fdm`, `xpl-app`)**: Real OAT-based wing ice accumulation in freezing precipitation (`-28% Cl`, `+45% Cd`) melted by **Wing / Engine Anti-Ice** (`atmospheric_icing_and_anti_ice` test).
- **Interactive Live-Verified Flight Checklists (`xpl-app`)**: Built-in **Aircraft → Interactive Flight Checklists** window (Pre-Flight, Takeoff, Approach & Landing) auto-verified live against `fdm.systems`, `controls`, and `fdm.state`.
- **Business Aviation GPU Showcases**: Added `p180_avanti_ferrari.png` (Piaggio P.180 Avanti Ferrari Team, 9 OBJ8 parts) and `cirrus_thejet_ksea.png` (Cirrus Vision SF50 V-tail jet, 6 OBJ8 parts).

## [0.7.0] - 2026-12-03

### Added
- **Real-Time GPU Landing / Taxi Spotlight Cone (`shader.wgsl` + `xpl-render`)**: Warm-white nose spotlight cone (`landing_light_pos` / `landing_light_dir`) physically illuminating asphalt runways, markings, and terrain up to 280 m ahead at dusk & night.
- **Airport Ground Services (`xpl-fdm`, `xpl-app`)**: Interactive **Pushback Tug** (Straight / Tail Left / Tail Right / Stop), **Ground Power Unit (GPU 28V)** for cold-and-dark startup, and **Quick Refuel 100%** (`ground_services_pushback_and_gpu` test).
- **Live TCAS Collision Avoidance Radar (`xpl-fdm/src/fms.rs`, `xpl-app`)**: Real-time `AiTrafficSystem::evaluate_tcas` scanning AI traffic for **TA (`TRAFFIC! TRAFFIC!`)** and **RA (`CLIMB! CLIMB!` / `DESCEND! DESCEND!`)** alerts with HUD banner & audio tone (`tcas_traffic_advisory_detection` test).
- **Twin-Engine Showcases**: Added `kingair_c90b_ksea.png` (Beechcraft KingAir C90B, 12 OBJ8 parts) and `baron_b58_sunset.png` (Beechcraft Baron B58 at golden sunset with USS Nimitz visible in Puget Sound).

## [0.6.0] - 2026-12-03

### Added
- **3D Aircraft Carrier Operations (`USS Nimitz` in Puget Sound)**: Added 330m × 76m 3D flight deck (`CARRIER_DECK_POS` / `carrier_deck_y_at`) with island superstructure, centerline/foul-line markings & 4 arrestor wires, **Steam Catapult Launch** (`trigger_catapult_launch`, 0 → 165 kt), **Tailhook Arrestor Wire** landing trap (`carrier_catapult_and_arrestor_wire` test), **Location → Go to Aircraft Carrier**, and `carrier_deck_ops.png`.
- **Live Aviation METAR Weather Parser (`xpl-fdm`, `xpl-app`)**: `WeatherState::apply_metar` parses wind/gusts (`21014G22KT`), visibility (`3SM`/`0800`), and precipitation (`-RA`, `+SN`, `TS`) with one-click presets in Weather & Sky (`parse_real_metar_strings` test).
- **Standard X-Plane UDP Telemetry Bridge (`DATA\0` & `RREF\0` in `xpl-net`)**: Encodes standard 36-byte `DATA\0` telemetry packets and decodes/answers `RREF\0` DataRef subscriptions compatible with ForeFlight, Little Navmap, and Air Manager (`xplane_udp_data_and_rref_protocol` test).
- **3D Jet Contrails & Wingtip Vortices (`xpl-app`)**: Live high-altitude contrails & high-G wingtip trails plus `b747_contrails_cruise.png` GPU capture.

## [0.5.0] - 2026-12-02

### Added
- **Karman Line Atmosphere (0..120 km), Rocket Propulsion & Space Sky (`xpl-world`, `xpl-fdm`, `shader.wgsl`)**: Extended `IsaAtmosphere` to 120 km near-vacuum, added vacuum-capable `EngineKind::Rocket` thrust + Orbital RCS attitude thrusters (`space_shuttle_orbital_rocket_and_rcs` test), and high-altitude orbital sky transition with glowing blue Earth limb & daytime stars (`space_shuttle_orbit.png`).
- **Procedural Cockpit Audio Alerts (`xpl-audio`)**: Synthesized zero-dependency PCM `SamplesBuffer` cockpit alerts — stall warning horn (`play_stall_warning`), GPWS approach tone (`play_gpws_beep`), and runway touchdown tire chirp (`play_touchdown_chirp`).
- **X-Plane `.fdr` Flight Data Recorder Export & Pilot Logbook (`xpl-config`, `xpl-app`)**: Export live `ReplayRecorder` telemetry to standard X-Plane `.fdr` format (`File -> Export Flight Data Recorder (.fdr)`), persistent `PilotLogbook` (`total_flight_sec`, `total_landings`, `max_mach`, `max_altitude_ft`) in `openxplane.toml`, and `logbook_and_fdr_export_roundtrip` test.
- **Glider & Orbital GPU Showcases**: Added `space_shuttle_orbit.png` (Space Shuttle Endeavour at 55 km) and `ask21_glider_soaring.png` (Schleicher ASK 21 soaring over KSEA).

## [0.4.0] - 2026-12-02

### Added
- **Procedural Rayleigh Sky Dome, Sun Disc & Night Starfield (`shader.wgsl` + `xpl-render`)**: Fullscreen `sky_pipeline` (`vs_sky` / `fs_sky`) rendering Rayleigh zenith-to-horizon gradients, warm twilight horizon bands, glowing Mie Sun disc, and twinkling procedural stars at night.
- **VTOL Thrust Vectoring (`AV-8B Harrier II`) & Seaplane Water Buoyancy (`CL-415`)**: Parsed `acf/_vect_EQ` and `acf/_start_on_water`, added 0°–90° vectored jet thrust + hover RCS attitude jets (`harrier_vtol_vertical_liftoff` test + `av8b_harrier_vtol.png`), and Archimedes water buoyancy + hydrodynamic step-taxi takeoff (`cl415_seaplane_water_takeoff` test).
- **Gliders, 3D Thermals & Winch Launch (`ASK21`)**: Parsed engine-less gliders (`acf/_num_engn == 0`), added 3D convective thermal updrafts, live variometer (`vario_mps`), `winch_launch()`, and `ask21_glider_thermal_soaring` test.
- **Live VOR/DME/ILS Radio Navigation & GPWS Callouts (`xpl-app`)**: Live `NAV1` station lock against `earth_nav.dat` with OBS radial CDI deviation, DME distance (NM), TO/FROM flag, cockpit HSI DataRefs, and GPWS approach callouts (`FIVE HUNDRED`, `MINIMUMS`, `ONE HUNDRED`, `FIFTY — RETARD`, `PULL UP!`).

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
