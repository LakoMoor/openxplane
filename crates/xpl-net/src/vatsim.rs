//! Pure-Rust VATSIM / IVAO FSD (Flight Simulator Daemon) TCP protocol client.
//!
//! Implements standard FSD packet encoding/decoding:
//! - Pilot login (`#AP`), flight plan (`$FP`), position updates (`@N` / `@S`)
//! - 32-bit PBH (Pitch / Bank / Heading / On-Ground) bitfield per FSD spec
//! - Radio text messages (`#TM`), METAR queries (`$AX`), and ATC controller tracking (`%`)

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// Pack `(pitch_deg, bank_deg, hdg_deg, on_ground)` into standard 32-bit FSD PBH integer.
pub fn encode_fsd_pbh(pitch_deg: f32, bank_deg: f32, hdg_deg: f32, on_ground: bool) -> u32 {
    let p_norm = ((-pitch_deg) / 360.0).rem_euclid(1.0);
    let b_norm = ((-bank_deg) / 360.0).rem_euclid(1.0);
    let h_norm = (hdg_deg / 360.0).rem_euclid(1.0);
    let p10 = ((p_norm * 1024.0).round() as u32) & 0x3FF;
    let b10 = ((b_norm * 1024.0).round() as u32) & 0x3FF;
    let h10 = ((h_norm * 1024.0).round() as u32) & 0x3FF;
    let og = if on_ground { 1u32 } else { 0u32 };
    (p10 << 22) | (b10 << 12) | (h10 << 2) | (og << 1)
}

/// Unpack a 32-bit FSD PBH integer into `(pitch_deg, bank_deg, hdg_deg, on_ground)`.
pub fn decode_fsd_pbh(pbh: u32) -> (f32, f32, f32, bool) {
    let p10 = (pbh >> 22) & 0x3FF;
    let b10 = (pbh >> 12) & 0x3FF;
    let h10 = (pbh >> 2) & 0x3FF;
    let on_ground = ((pbh >> 1) & 1) != 0;

    let mut pitch = -(p10 as f32 / 1024.0) * 360.0;
    if pitch < -180.0 {
        pitch += 360.0;
    }
    let mut bank = -(b10 as f32 / 1024.0) * 360.0;
    if bank < -180.0 {
        bank += 360.0;
    }
    let hdg = (h10 as f32 / 1024.0) * 360.0;
    (pitch, bank, hdg, on_ground)
}

#[derive(Debug, Clone)]
pub struct VatsimPilot {
    pub callsign: String,
    pub squawk: u16,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_ft: f32,
    pub gs_kts: f32,
    pub pitch_deg: f32,
    pub bank_deg: f32,
    pub heading_deg: f32,
    pub on_ground: bool,
    pub last_seen: Instant,
}

#[derive(Debug, Clone)]
pub struct VatsimController {
    pub callsign: String,
    pub freq_mhz: f32,
    pub lat_deg: f64,
    pub lon_deg: f64,
}

#[derive(Debug, Clone)]
pub struct VatsimFlightPlan {
    pub callsign: String,
    pub aircraft_icao: String,
    pub dep_icao: String,
    pub dest_icao: String,
    pub cruise_alt_ft: u32,
    pub tas_kts: u32,
    pub route: String,
    pub remarks: String,
}

#[allow(clippy::too_many_arguments)]
pub fn encode_fsd_pilot_position(
    callsign: &str,
    mode_c: bool,
    ident: bool,
    squawk: u16,
    lat_deg: f64,
    lon_deg: f64,
    alt_ft: f32,
    gs_kts: f32,
    pitch_deg: f32,
    bank_deg: f32,
    hdg_deg: f32,
    on_ground: bool,
) -> String {
    let mode = if ident {
        "Y"
    } else if mode_c {
        "N"
    } else {
        "S"
    };
    let pbh = encode_fsd_pbh(pitch_deg, bank_deg, hdg_deg, on_ground);
    format!(
        "@{mode}:{callsign}:{squawk:04}:1:{lat_deg:.5}:{lon_deg:.5}:{:.0}:{:.0}:{pbh}:0\r\n",
        alt_ft.round(),
        gs_kts.round()
    )
}

pub fn parse_fsd_pilot_position(line: &str) -> Option<VatsimPilot> {
    let rest = line.strip_prefix('@')?;
    let parts: Vec<&str> = rest.split(':').collect();
    if parts.len() < 9 {
        return None;
    }
    let callsign = parts[1].trim().to_string();
    let squawk = parts[2].trim().parse::<u16>().unwrap_or(2000);
    let lat_deg = parts[4].trim().parse::<f64>().ok()?;
    let lon_deg = parts[5].trim().parse::<f64>().ok()?;
    let alt_ft = parts[6].trim().parse::<f32>().ok()?;
    let gs_kts = parts[7].trim().parse::<f32>().unwrap_or(0.0);
    let pbh = parts[8].trim().parse::<u32>().unwrap_or(0);
    let (pitch_deg, bank_deg, heading_deg, on_ground) = decode_fsd_pbh(pbh);
    Some(VatsimPilot {
        callsign,
        squawk,
        lat_deg,
        lon_deg,
        alt_ft,
        gs_kts,
        pitch_deg,
        bank_deg,
        heading_deg,
        on_ground,
        last_seen: Instant::now(),
    })
}

pub fn encode_fsd_flight_plan(fp: &VatsimFlightPlan) -> String {
    format!(
        "$FP{}:SERVER:I:{}:{}:{}:0000:0000:{}:{}:02:00:04:00::{}:{}\r\n",
        fp.callsign,
        fp.aircraft_icao,
        fp.tas_kts,
        fp.dep_icao,
        fp.cruise_alt_ft,
        fp.dest_icao,
        fp.remarks,
        fp.route
    )
}

pub fn encode_fsd_text(from_callsign: &str, freq_mhz: f32, msg: &str) -> String {
    let freq_khz = ((freq_mhz - 100.0) * 1000.0).round() as i32;
    format!("#TM{from_callsign}:@{freq_khz}:{msg}\r\n")
}

/// Non-blocking TCP FSD client for VATSIM / local FSD servers.
pub struct VatsimClient {
    stream: TcpStream,
    rx_buf: String,
    pub callsign: String,
    pub pilots: HashMap<String, VatsimPilot>,
    pub controllers: HashMap<String, VatsimController>,
    pub chat_log: Vec<String>,
    last_tx: Instant,
}

impl VatsimClient {
    pub fn connect(
        server_addr: &str,
        callsign: &str,
        cid: &str,
        password: &str,
        realname: &str,
    ) -> Result<Self, String> {
        let addr = server_addr
            .to_socket_addrs()
            .map_err(|e| format!("DNS error: {e}"))?
            .next()
            .ok_or_else(|| "No address resolved".to_string())?;
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .map_err(|e| format!("TCP connect failed: {e}"))?;
        let _ = stream.set_nonblocking(true);

        let login = format!("#AP{callsign}:SERVER:{cid}:{password}:1:9:1:{realname}\r\n");
        let _ = stream.write_all(login.as_bytes());

        Ok(Self {
            stream,
            rx_buf: String::new(),
            callsign: callsign.to_string(),
            pilots: HashMap::new(),
            controllers: HashMap::new(),
            chat_log: vec![format!("Connected to FSD {server_addr} as {callsign}")],
            last_tx: Instant::now() - Duration::from_secs(5),
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_position(
        &mut self,
        mode_c: bool,
        ident: bool,
        squawk: u16,
        lat_deg: f64,
        lon_deg: f64,
        alt_ft: f32,
        gs_kts: f32,
        pitch_deg: f32,
        bank_deg: f32,
        hdg_deg: f32,
        on_ground: bool,
    ) {
        if self.last_tx.elapsed() < Duration::from_millis(1000) && !ident {
            return;
        }
        self.last_tx = Instant::now();
        let pkt = encode_fsd_pilot_position(
            &self.callsign,
            mode_c,
            ident,
            squawk,
            lat_deg,
            lon_deg,
            alt_ft,
            gs_kts,
            pitch_deg,
            bank_deg,
            hdg_deg,
            on_ground,
        );
        let _ = self.stream.write_all(pkt.as_bytes());
    }

    pub fn file_flight_plan(&mut self, fp: &VatsimFlightPlan) {
        let pkt = encode_fsd_flight_plan(fp);
        let _ = self.stream.write_all(pkt.as_bytes());
        self.push_chat(format!(
            "Filed FP: {} -> {} FL{:03} ({})",
            fp.dep_icao,
            fp.dest_icao,
            fp.cruise_alt_ft / 100,
            fp.aircraft_icao
        ));
    }

    pub fn send_text(&mut self, freq_mhz: f32, msg: &str) {
        let pkt = encode_fsd_text(&self.callsign, freq_mhz, msg);
        let _ = self.stream.write_all(pkt.as_bytes());
        self.push_chat(format!("[{freq_mhz:.3}] {}: {msg}", self.callsign));
    }

    pub fn request_metar(&mut self, icao: &str) {
        let pkt = format!("$AX{}:SERVER:METAR:{icao}\r\n", self.callsign);
        let _ = self.stream.write_all(pkt.as_bytes());
    }

    pub fn poll(&mut self) {
        let mut buf = [0u8; 4096];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    self.rx_buf.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
                Err(_) => break,
            }
        }
        while let Some(pos) = self.rx_buf.find('\n') {
            let line = self.rx_buf[..pos].trim().to_string();
            self.rx_buf.drain(..=pos);
            self.handle_line(&line);
        }
        // Expire stale pilots (> 45s without update)
        self.pilots
            .retain(|_, p| p.last_seen.elapsed() < Duration::from_secs(45));
    }

    fn handle_line(&mut self, line: &str) {
        if line.starts_with('@') {
            if let Some(p) = parse_fsd_pilot_position(line) {
                if p.callsign != self.callsign {
                    self.pilots.insert(p.callsign.clone(), p);
                }
            }
        } else if let Some(rest) = line.strip_prefix("#TM") {
            let parts: Vec<&str> = rest.splitn(3, ':').collect();
            if parts.len() == 3 {
                self.push_chat(format!("{} -> {}: {}", parts[0], parts[1], parts[2]));
            }
        } else if let Some(rest) = line.strip_prefix('%') {
            let parts: Vec<&str> = rest.split(':').collect();
            if parts.len() >= 7 {
                let cs = parts[0].to_string();
                let freq_khz = parts[1].parse::<f32>().unwrap_or(22800.0);
                let lat = parts[5].parse::<f64>().unwrap_or(0.0);
                let lon = parts[6].parse::<f64>().unwrap_or(0.0);
                self.controllers.insert(
                    cs.clone(),
                    VatsimController {
                        callsign: cs,
                        freq_mhz: 100.0 + freq_khz / 1000.0,
                        lat_deg: lat,
                        lon_deg: lon,
                    },
                );
            }
        }
    }

    fn push_chat(&mut self, msg: String) {
        self.chat_log.push(msg);
        if self.chat_log.len() > 40 {
            self.chat_log.remove(0);
        }
    }
}

impl Drop for VatsimClient {
    fn drop(&mut self) {
        let quit = format!("#DP{}:SERVER\r\n", self.callsign);
        let _ = self.stream.write_all(quit.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vatsim_fsd_pbh_and_packet_roundtrip() {
        let pbh = encode_fsd_pbh(7.5, -18.0, 274.0, false);
        let (p, b, h, og) = decode_fsd_pbh(pbh);
        assert!((p - 7.5).abs() < 0.8, "pitch mismatch: {p}");
        assert!((b + 18.0).abs() < 0.8, "bank mismatch: {b}");
        assert!((h - 274.0).abs() < 0.8, "hdg mismatch: {h}");
        assert!(!og);

        let pkt = encode_fsd_pilot_position(
            "DAL412", true, false, 4521, 47.449, -122.309, 3500.0, 185.0, 4.0, 12.0, 160.0, false,
        );
        let parsed = parse_fsd_pilot_position(pkt.trim()).expect("parse @N FSD packet");
        assert_eq!(parsed.callsign, "DAL412");
        assert_eq!(parsed.squawk, 4521);
        assert!((parsed.alt_ft - 3500.0).abs() < 1.0);
        assert!((parsed.heading_deg - 160.0).abs() < 0.8);

        let fp = encode_fsd_flight_plan(&VatsimFlightPlan {
            callsign: "DAL412".to_string(),
            aircraft_icao: "B738".to_string(),
            dep_icao: "KSEA".to_string(),
            dest_icao: "KSFO".to_string(),
            cruise_alt_ft: 35000,
            tas_kts: 450,
            route: "SEA J1 LMT RBL".to_string(),
            remarks: "/V/".to_string(),
        });
        assert!(fp.starts_with("$FPDAL412:SERVER:I:B738:450:KSEA:"));
        assert!(encode_fsd_text("DAL412", 122.800, "KSEA traffic").starts_with("#TMDAL412:@22800:"));
    }
}
