use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Spatial & environmental parameters for the multi-channel 3D aircraft audio mixer.
#[derive(Debug, Clone, Copy, Default)]
pub struct SpatialAudioParams {
    pub rpm: f32,
    pub design_rpm: f32,
    pub throttle: f32,
    pub ias_kts: f32,
    pub ground_speed_kts: f32,
    pub on_ground: bool,
    pub precipitation: f32,
    pub gear_ratio: f32,
    pub flaps_ratio: f32,
    pub is_exterior: bool,
    pub camera_dist_m: f32,
    /// Relative velocity of aircraft toward listener (+m/s approaching, -m/s receding)
    pub radial_vel_mps: f32,
    pub reverse_thrust: bool,
}

/// Compute Doppler pitch shift ratio from radial velocity (+ approaching -> higher pitch).
pub fn compute_doppler_pitch(radial_vel_mps: f32) -> f32 {
    const SPEED_OF_SOUND: f32 = 340.29;
    let v = radial_vel_mps.clamp(-220.0, 220.0);
    (SPEED_OF_SOUND / (SPEED_OF_SOUND - v)).clamp(0.55, 1.75)
}

/// Compute distance & cockpit-enclosure attenuation multiplier (`0.05..1.0`).
pub fn compute_distance_attenuation(dist_m: f32, is_exterior: bool) -> f32 {
    if !is_exterior {
        // Inside enclosed cockpit: damped engine volume
        return 0.62;
    }
    let d = dist_m.max(4.0);
    (18.0 / (18.0 + (d - 4.0) * 0.65)).clamp(0.06, 1.0)
}

/// Real-time multi-channel 3D aircraft audio engine loading X-Plane 10 `sounds/engine/*.wav` loops,
/// procedural aerodynamic wind / rain / runway-roll beds, Doppler & distance attenuation,
/// and cockpit avionic alerts.
pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    engine_sink: Option<Sink>,
    prop_sink: Option<Sink>,
    wind_sink: Option<Sink>,
    rain_sink: Option<Sink>,
    roll_sink: Option<Sink>,
    last_alert_time: Instant,
    pub muted: bool,
    pub loaded_engine_wav: Option<String>,
    pub loaded_prop_wav: Option<String>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let past = Instant::now() - Duration::from_secs(5);
        match OutputStream::try_default() {
            Ok((stream, handle)) => {
                let wind_sink = start_looping_procedural(&handle, build_wind_loop());
                let rain_sink = start_looping_procedural(&handle, build_rain_loop());
                let roll_sink = start_looping_procedural(&handle, build_roll_loop());
                Self {
                    _stream: Some(stream),
                    handle: Some(handle),
                    engine_sink: None,
                    prop_sink: None,
                    wind_sink,
                    rain_sink,
                    roll_sink,
                    last_alert_time: past,
                    muted: false,
                    loaded_engine_wav: None,
                    loaded_prop_wav: None,
                }
            }
            Err(e) => {
                log::warn!("Audio output unavailable ({e}); running silent");
                Self {
                    _stream: None,
                    handle: None,
                    engine_sink: None,
                    prop_sink: None,
                    wind_sink: None,
                    rain_sink: None,
                    roll_sink: None,
                    last_alert_time: past,
                    muted: true,
                    loaded_engine_wav: None,
                    loaded_prop_wav: None,
                }
            }
        }
    }

    pub fn load_aircraft_sounds(&mut self, aircraft_dir: &Path) {
        self.stop();
        let Some(handle) = self.handle.as_ref() else {
            return;
        };

        let engine_dir = aircraft_dir.join("sounds/engine");
        let (mut eng_wav, mut prop_wav) = find_engine_wavs(&engine_dir);
        // Fallback to global X-Plane Resources/sounds/engine if aircraft bundles no custom .wav
        if eng_wav.is_none() {
            if let Some(xp_root) = aircraft_dir
                .ancestors()
                .find(|a| a.join("Resources/sounds/engine").is_dir())
            {
                let (g_eng, g_prop) = find_engine_wavs(&xp_root.join("Resources/sounds/engine"));
                if eng_wav.is_none() {
                    eng_wav = g_eng;
                }
                if prop_wav.is_none() {
                    prop_wav = g_prop;
                }
            }
        }

        if let Some(path) = eng_wav {
            if let Some(sink) = start_looping_wav(handle, &path) {
                self.loaded_engine_wav = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string);
                self.engine_sink = Some(sink);
            }
        }
        if let Some(path) = prop_wav {
            if let Some(sink) = start_looping_wav(handle, &path) {
                self.loaded_prop_wav = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string);
                self.prop_sink = Some(sink);
            }
        }
    }

    pub fn update(&mut self, rpm: f32, design_rpm: f32, throttle: f32) {
        self.update_spatial(&SpatialAudioParams {
            rpm,
            design_rpm,
            throttle,
            ..Default::default()
        });
    }

    /// Update all 5 real-time audio channels with 3D spatial attenuation & Doppler shift.
    pub fn update_spatial(&mut self, p: &SpatialAudioParams) {
        let rpm_norm = (p.rpm / p.design_rpm.max(1000.0)).clamp(0.25, 1.35);
        let master = if self.muted { 0.0 } else { 1.0 };
        let atten = compute_distance_attenuation(p.camera_dist_m, p.is_exterior);
        let doppler = if p.is_exterior {
            compute_doppler_pitch(p.radial_vel_mps)
        } else {
            1.0
        };
        let rev_boost = if p.reverse_thrust { 1.28 } else { 1.0 };

        if let Some(sink) = &self.engine_sink {
            sink.set_speed(((0.65 + rpm_norm * 0.65) * doppler).clamp(0.45, 2.0));
            sink.set_volume(((0.18 + p.throttle * 0.42) * rev_boost * atten * master).min(1.0));
        }
        if let Some(sink) = &self.prop_sink {
            sink.set_speed(((0.60 + rpm_norm * 0.75) * doppler).clamp(0.45, 2.0));
            sink.set_volume(((0.08 + p.throttle * 0.32) * atten * master).min(1.0));
        }
        if let Some(sink) = &self.wind_sink {
            let drag_factor = 1.0 + 0.35 * p.gear_ratio + 0.25 * p.flaps_ratio;
            let wind_vol = ((p.ias_kts / 260.0).powf(1.4) * 0.32 * drag_factor).clamp(0.0, 0.42);
            sink.set_speed((0.75 + (p.ias_kts / 240.0) * 0.75).clamp(0.65, 1.7));
            sink.set_volume(wind_vol * master * if p.is_exterior { atten } else { 1.0 });
        }
        if let Some(sink) = &self.rain_sink {
            let rain_vol = (p.precipitation.clamp(0.0, 1.0) * if p.is_exterior { 0.14 } else { 0.28 }).clamp(0.0, 0.32);
            sink.set_volume(rain_vol * master);
        }
        if let Some(sink) = &self.roll_sink {
            let roll_vol = if p.on_ground && p.ground_speed_kts > 2.0 {
                (p.ground_speed_kts / 90.0).clamp(0.0, 1.0) * 0.28
            } else {
                0.0
            };
            sink.set_speed((0.7 + (p.ground_speed_kts / 80.0) * 0.8).clamp(0.65, 1.6));
            sink.set_volume(roll_vol * master);
        }
    }

    /// Crisp tactile cockpit switch click.
    pub fn play_switch_click(&mut self) {
        self.play_tone(1950.0, 0.025, 0.14, Duration::from_millis(45));
    }

    /// Classic airliner Autopilot Disconnect cavalry-charge alert.
    pub fn play_ap_disconnect(&mut self) {
        self.play_tone(960.0, 0.28, 0.22, Duration::from_millis(600));
    }

    /// Airliner Vmo/Mmo overspeed clacker tick.
    pub fn play_overspeed_clacker(&mut self) {
        self.play_tone(1480.0, 0.055, 0.20, Duration::from_millis(160));
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.engine_sink.take() {
            s.stop();
        }
        if let Some(s) = self.prop_sink.take() {
            s.stop();
        }
        self.loaded_engine_wav = None;
        self.loaded_prop_wav = None;
    }

    /// Synthesize a classic Cessna/GA stall warning horn beep (rate-limited).
    pub fn play_stall_warning(&mut self) {
        self.play_tone(1180.0, 0.16, 0.18, Duration::from_millis(380));
    }

    /// Synthesize a GPWS approach/sink-rate alert tone (rate-limited).
    pub fn play_gpws_beep(&mut self) {
        self.play_tone(880.0, 0.22, 0.22, Duration::from_millis(900));
    }

    /// Synthesize a brief tire-chirp screech on runway touchdown.
    pub fn play_touchdown_chirp(&mut self) {
        if self.muted {
            return;
        }
        let Some(handle) = self.handle.as_ref() else {
            return;
        };
        let sr = 22_050u32;
        let len = (sr as f32 * 0.14) as usize;
        let mut samples = Vec::with_capacity(len);
        for i in 0..len {
            let t = i as f32 / sr as f32;
            let env = (1.0 - t / 0.14).max(0.0);
            let freq = 2400.0 - t * 6500.0;
            let s = (t * freq * std::f32::consts::TAU).sin() * 0.65
                + ((i as f32 * 13.7).sin() * 0.35);
            samples.push(s * env * 0.18);
        }
        if let Ok(sink) = Sink::try_new(handle) {
            sink.append(SamplesBuffer::new(1, sr, samples));
            sink.detach();
        }
    }

    fn play_tone(&mut self, freq_hz: f32, dur_sec: f32, gain: f32, cooldown: Duration) {
        if self.muted || self.last_alert_time.elapsed() < cooldown {
            return;
        }
        let Some(handle) = self.handle.as_ref() else {
            return;
        };
        self.last_alert_time = Instant::now();
        let sr = 22_050u32;
        let len = (sr as f32 * dur_sec) as usize;
        let mut samples = Vec::with_capacity(len);
        for i in 0..len {
            let t = i as f32 / sr as f32;
            let env = (t / 0.01).min(1.0) * ((dur_sec - t) / 0.015).clamp(0.0, 1.0);
            let s = (t * freq_hz * std::f32::consts::TAU).sin();
            samples.push(s * env * gain);
        }
        if let Ok(sink) = Sink::try_new(handle) {
            sink.append(SamplesBuffer::new(1, sr, samples));
            sink.detach();
        }
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn find_engine_wavs(dir: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut eng = None;
    let mut prop = None;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if !lower.ends_with(".wav") {
                continue;
            }
            if eng.is_none() && (lower.contains("engn") || lower.contains("jet") || lower.contains("inn")) {
                eng = Some(p.clone());
            }
            if prop.is_none() && lower.contains("prop") {
                prop = Some(p);
            }
        }
    }
    (eng, prop)
}

fn start_looping_wav(handle: &OutputStreamHandle, path: &Path) -> Option<Sink> {
    let file = File::open(path).ok()?;
    let source = Decoder::new(BufReader::new(file)).ok()?.repeat_infinite();
    let sink = Sink::try_new(handle).ok()?;
    sink.set_volume(0.0);
    sink.append(source);
    Some(sink)
}

fn start_looping_procedural(handle: &OutputStreamHandle, samples: Vec<f32>) -> Option<Sink> {
    let sink = Sink::try_new(handle).ok()?;
    sink.set_volume(0.0);
    sink.append(SamplesBuffer::new(1, 22_050, samples).repeat_infinite());
    Some(sink)
}

fn build_wind_loop() -> Vec<f32> {
    let len = 22_050;
    let mut out = Vec::with_capacity(len);
    let mut state = 0x1234_5678u32;
    let mut lp = 0.0f32;
    for _ in 0..len {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = ((state >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0;
        lp = lp * 0.88 + white * 0.12;
        out.push(lp * 0.45);
    }
    out
}

fn build_rain_loop() -> Vec<f32> {
    let len = 22_050;
    let mut out = Vec::with_capacity(len);
    let mut state = 0x9e37_79b9u32;
    let mut prev = 0.0f32;
    for _ in 0..len {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = ((state >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0;
        let hp = white - prev * 0.65;
        prev = white;
        out.push(hp * 0.30);
    }
    out
}

fn build_roll_loop() -> Vec<f32> {
    let len = 22_050;
    let mut out = Vec::with_capacity(len);
    let mut state = 0x55aa_1357u32;
    let mut lp = 0.0f32;
    for i in 0..len {
        let t = i as f32 / 22_050.0;
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let white = ((state >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0;
        lp = lp * 0.96 + white * 0.04;
        let joint = (t * 42.0 * std::f32::consts::TAU).sin() * 0.15;
        out.push((lp * 0.8 + joint) * 0.5);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_spatial_doppler_and_multichannel_mixing() {
        // Approaching aircraft shifts pitch up; receding shifts pitch down
        let approaching = compute_doppler_pitch(80.0);
        let receding = compute_doppler_pitch(-80.0);
        assert!(approaching > 1.2 && receding < 0.85);
        // Exterior attenuation drops with distance; cockpit interior is damped
        let near = compute_distance_attenuation(5.0, true);
        let far = compute_distance_attenuation(150.0, true);
        let cockpit = compute_distance_attenuation(0.5, false);
        assert!(near > far && far < 0.25 && cockpit < near);
        // Procedural loops produce non-silent bounded PCM buffers
        let wind = build_wind_loop();
        let rain = build_rain_loop();
        let roll = build_roll_loop();
        assert_eq!(wind.len(), 22_050);
        assert!(wind.iter().any(|&s| s.abs() > 0.01));
        assert!(rain.iter().any(|&s| s.abs() > 0.01));
        assert!(roll.iter().any(|&s| s.abs() > 0.01));
    }

    #[test]
    fn load_real_xplane_wav_engine_sample() {
        let xp = Path::new("/Users/lakomoor/ported/XPL/X-Plane 10");
        let c172_sounds = xp.join("Aircraft/General Aviation/Cessna 172SP/sounds/engine");
        let fallback_sounds = xp.join("Resources/sounds/engine");
        let dir = if c172_sounds.is_dir() {
            c172_sounds
        } else if fallback_sounds.is_dir() {
            fallback_sounds
        } else {
            return;
        };
        let (eng, _prop) = find_engine_wavs(&dir);
        let path = eng.expect("expected at least one real X-Plane .wav engine sample");
        let file = File::open(&path).expect("open real X-Plane .wav");
        let dec = Decoder::new(BufReader::new(file)).expect("decode real X-Plane .wav");
        assert!(dec.sample_rate() >= 8000, "expected valid WAV sample rate");
    }
}
