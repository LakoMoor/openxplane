use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Real-time aircraft audio engine loading X-Plane 10 `sounds/engine/*.wav` loops,
/// modulating pitch & gain from live RPM/throttle, and synthesizing cockpit alerts.
pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    engine_sink: Option<Sink>,
    prop_sink: Option<Sink>,
    last_alert_time: Instant,
    pub muted: bool,
    pub loaded_engine_wav: Option<String>,
    pub loaded_prop_wav: Option<String>,
}

impl AudioEngine {
    pub fn new() -> Self {
        let past = Instant::now() - Duration::from_secs(5);
        match OutputStream::try_default() {
            Ok((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
                engine_sink: None,
                prop_sink: None,
                last_alert_time: past,
                muted: false,
                loaded_engine_wav: None,
                loaded_prop_wav: None,
            },
            Err(e) => {
                log::warn!("Audio output unavailable ({e}); running silent");
                Self {
                    _stream: None,
                    handle: None,
                    engine_sink: None,
                    prop_sink: None,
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
        let rpm_norm = (rpm / design_rpm.max(1000.0)).clamp(0.25, 1.35);
        let master = if self.muted { 0.0 } else { 1.0 };

        if let Some(sink) = &self.engine_sink {
            sink.set_speed((0.65 + rpm_norm * 0.65).clamp(0.45, 1.8));
            sink.set_volume((0.18 + throttle * 0.42) * master);
        }
        if let Some(sink) = &self.prop_sink {
            sink.set_speed((0.60 + rpm_norm * 0.75).clamp(0.45, 1.9));
            sink.set_volume((0.08 + throttle * 0.32) * master);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
