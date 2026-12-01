use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

/// Real-time aircraft audio engine loading X-Plane 10 `sounds/engine/*.wav` loops
/// and modulating pitch & gain from live RPM and throttle.
pub struct AudioEngine {
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    engine_sink: Option<Sink>,
    prop_sink: Option<Sink>,
    pub muted: bool,
    pub loaded_engine_wav: Option<String>,
    pub loaded_prop_wav: Option<String>,
}

impl AudioEngine {
    pub fn new() -> Self {
        match OutputStream::try_default() {
            Ok((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
                engine_sink: None,
                prop_sink: None,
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
        let (eng_wav, prop_wav) = find_engine_wavs(&engine_dir);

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
