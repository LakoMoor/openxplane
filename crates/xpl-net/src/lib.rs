//! Native UDP multiplayer networking (`OXPL` v1 binary protocol) for OpenXPlane.

pub mod vatsim;
pub use vatsim::{
    decode_fsd_pbh, encode_fsd_pbh, VatsimClient, VatsimController, VatsimFlightPlan, VatsimPilot,
};

use glam::{Quat, Vec3};
use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const MAGIC: &[u8; 4] = b"OXPL";
const VERSION: u8 = 1;
const PACKET_SIZE: usize = 68;

#[derive(Debug, Clone)]
pub struct PeerAircraftState {
    pub callsign: String,
    pub position_m: Vec3,
    pub orientation: Quat,
    pub ias_kts: f32,
    pub prop_angle_deg: f32,
    pub last_seen: Instant,
}

pub struct MultiplayerClient {
    socket: UdpSocket,
    pub peer_target: SocketAddr,
    pub peers: HashMap<String, PeerAircraftState>,
}

impl MultiplayerClient {
    pub fn bind(bind_addr: &str, peer_addr: &str) -> Result<Self, String> {
        let socket = UdpSocket::bind(bind_addr).map_err(|e| format!("bind {bind_addr}: {e}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|e| format!("nonblocking: {e}"))?;
        let peer_target: SocketAddr = peer_addr
            .parse()
            .map_err(|e| format!("invalid peer addr {peer_addr}: {e}"))?;
        Ok(Self {
            socket,
            peer_target,
            peers: HashMap::new(),
        })
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.local_addr().ok()
    }

    pub fn send_state(
        &self,
        callsign: &str,
        position_m: Vec3,
        orientation: Quat,
        ias_kts: f32,
        prop_angle_deg: f32,
    ) {
        let pkt = encode_packet(callsign, position_m, orientation, ias_kts, prop_angle_deg);
        let _ = self.socket.send_to(&pkt, self.peer_target);
    }

    pub fn poll(&mut self, own_callsign: &str) {
        let mut buf = [0u8; 256];
        while let Ok((n, _src)) = self.socket.recv_from(&mut buf) {
            if n >= PACKET_SIZE {
                if let Some(peer) = decode_packet(&buf[..PACKET_SIZE]) {
                    if peer.callsign != own_callsign {
                        self.peers.insert(peer.callsign.clone(), peer);
                    }
                }
            }
        }
        // Expire peers not heard from in 5 seconds
        let now = Instant::now();
        self.peers
            .retain(|_, p| now.duration_since(p.last_seen) < Duration::from_secs(5));
    }
}

pub fn encode_packet(
    callsign: &str,
    pos: Vec3,
    rot: Quat,
    ias_kts: f32,
    prop_angle_deg: f32,
) -> [u8; PACKET_SIZE] {
    let mut out = [0u8; PACKET_SIZE];
    out[0..4].copy_from_slice(MAGIC);
    out[4] = VERSION;
    let cs = callsign.as_bytes();
    let cs_len = cs.len().min(15);
    out[5] = cs_len as u8;
    out[6..6 + cs_len].copy_from_slice(&cs[..cs_len]);
    // 22..34: pos (3 x f32)
    out[22..26].copy_from_slice(&pos.x.to_le_bytes());
    out[26..30].copy_from_slice(&pos.y.to_le_bytes());
    out[30..34].copy_from_slice(&pos.z.to_le_bytes());
    // 34..50: quat (4 x f32)
    out[34..38].copy_from_slice(&rot.x.to_le_bytes());
    out[38..42].copy_from_slice(&rot.y.to_le_bytes());
    out[42..46].copy_from_slice(&rot.z.to_le_bytes());
    out[46..50].copy_from_slice(&rot.w.to_le_bytes());
    // 50..58: ias, prop_angle
    out[50..54].copy_from_slice(&ias_kts.to_le_bytes());
    out[54..58].copy_from_slice(&prop_angle_deg.to_le_bytes());
    out
}

pub fn decode_packet(data: &[u8]) -> Option<PeerAircraftState> {
    if data.len() < PACKET_SIZE || &data[0..4] != MAGIC || data[4] != VERSION {
        return None;
    }
    let cs_len = (data[5] as usize).min(15);
    let callsign = String::from_utf8_lossy(&data[6..6 + cs_len]).to_string();
    let f = |i: usize| f32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let position_m = Vec3::new(f(22), f(26), f(30));
    let orientation = Quat::from_xyzw(f(34), f(38), f(42), f(46)).normalize();
    let ias_kts = f(50);
    let prop_angle_deg = f(54);
    Some(PeerAircraftState {
        callsign,
        position_m,
        orientation,
        ias_kts,
        prop_angle_deg,
        last_seen: Instant::now(),
    })
}

/// Standard X-Plane UDP `DATA\0` packet encoder (5-byte header + N × 36-byte groups)
/// compatible with ForeFlight, Little Navmap, Air Manager, and SimVim.
pub fn encode_xplane_data_packet(groups: &[(i32, [f32; 8])]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + groups.len() * 36);
    out.extend_from_slice(b"DATA\0");
    for &(idx, vals) in groups {
        out.extend_from_slice(&idx.to_le_bytes());
        for v in vals {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out
}

/// Decoded X-Plane UDP `RREF\0` DataRef subscription request.
#[derive(Debug, Clone)]
pub struct RrefRequest {
    pub freq_hz: i32,
    pub sender_id: i32,
    pub dataref: String,
}

/// Parse an incoming X-Plane `RREF\0` subscription packet (413 bytes).
pub fn decode_xplane_rref_request(data: &[u8]) -> Option<RrefRequest> {
    if data.len() < 13 || &data[0..4] != b"RREF" {
        return None;
    }
    let freq_hz = i32::from_le_bytes(data[5..9].try_into().ok()?);
    let sender_id = i32::from_le_bytes(data[9..13].try_into().ok()?);
    let raw_name = &data[13..data.len().min(413)];
    let end = raw_name.iter().position(|&b| b == 0).unwrap_or(raw_name.len());
    let dataref = String::from_utf8_lossy(&raw_name[..end]).trim().to_string();
    Some(RrefRequest {
        freq_hz,
        sender_id,
        dataref,
    })
}

/// Encode an X-Plane `RREF\0` telemetry response packet (`[(sender_id, value)]`).
pub fn encode_xplane_rref_response(entries: &[(i32, f32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + entries.len() * 8);
    out.extend_from_slice(b"RREF\0");
    for &(id, val) in entries {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
    }
    out
}

/// Encode a standard 509-byte X-Plane `DREF\0` write packet (`value: f32` + 500-byte NUL-padded name).
pub fn encode_xplane_dref_packet(dataref: &str, value: f32) -> Vec<u8> {
    let mut pkt = vec![0u8; 509];
    pkt[0..5].copy_from_slice(b"DREF\0");
    pkt[5..9].copy_from_slice(&value.to_le_bytes());
    let bytes = dataref.as_bytes();
    let n = bytes.len().min(499);
    pkt[9..9 + n].copy_from_slice(&bytes[..n]);
    pkt
}

/// Decode a standard X-Plane `DREF\0` DataRef write packet.
pub fn decode_xplane_dref_packet(data: &[u8]) -> Option<(String, f32)> {
    if data.len() < 10 || &data[0..4] != b"DREF" {
        return None;
    }
    let val = f32::from_le_bytes(data[5..9].try_into().ok()?);
    let raw = &data[9..];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let name = std::str::from_utf8(&raw[..end]).ok()?.trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some((name, val))
    }
}

/// Encode a standard X-Plane `CMND\0` command trigger packet.
pub fn encode_xplane_cmnd_packet(command: &str) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(6 + command.len());
    pkt.extend_from_slice(b"CMND\0");
    pkt.extend_from_slice(command.as_bytes());
    pkt.push(0);
    pkt
}

/// Decode a standard X-Plane `CMND\0` command trigger packet.
pub fn decode_xplane_cmnd_packet(data: &[u8]) -> Option<String> {
    if data.len() < 6 || &data[0..4] != b"CMND" {
        return None;
    }
    let raw = &data[5..];
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let cmd = std::str::from_utf8(&raw[..end]).ok()?.trim().to_string();
    if cmd.is_empty() {
        None
    } else {
        Some(cmd)
    }
}

/// Encode a ForeFlight / SkyDemon / Little Navmap EFB `XGPS` broadcast sentence (UDP port 49002).
pub fn encode_foreflight_xgps(
    lon_deg: f64,
    lat_deg: f64,
    alt_msl_m: f32,
    track_deg: f32,
    gs_mps: f32,
) -> String {
    format!(
        "XGPSOpenXPlane,{lon_deg:.6},{lat_deg:.6},{alt_msl_m:.1},{track_deg:.1},{gs_mps:.1}"
    )
}

/// Encode a ForeFlight / EFB `XATT` attitude broadcast sentence (UDP port 49002).
pub fn encode_foreflight_xatt(hdg_deg: f32, pitch_deg: f32, roll_deg: f32) -> String {
    format!("XATTOpenXPlane,{hdg_deg:.1},{pitch_deg:.1},{roll_deg:.1}")
}

/// Live non-blocking X-Plane UDP Server (`:49000` for `DREF`/`CMND`/`RREF`) & ForeFlight EFB (`:49002`).
pub struct XplaneUdpBridge {
    socket: UdpSocket,
    rref_subs: Vec<(SocketAddr, RrefRequest)>,
    pub foreflight_target: Option<SocketAddr>,
    last_efb_tx: Instant,
}

#[derive(Debug, Default)]
pub struct UdpBridgeEvents {
    pub dataref_writes: Vec<(String, f32)>,
    pub commands: Vec<String>,
}

impl XplaneUdpBridge {
    pub fn bind(bind_addr: &str) -> Result<Self, String> {
        let socket = UdpSocket::bind(bind_addr).map_err(|e| format!("UDP bind failed: {e}"))?;
        let _ = socket.set_nonblocking(true);
        Ok(Self {
            socket,
            rref_subs: Vec::new(),
            foreflight_target: "127.0.0.1:49002".parse().ok(),
            last_efb_tx: Instant::now() - Duration::from_secs(2),
        })
    }

    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.socket.local_addr().ok()
    }

    /// Poll all incoming `DREF`, `CMND`, and `RREF` packets without blocking.
    pub fn poll(&mut self) -> UdpBridgeEvents {
        let mut ev = UdpBridgeEvents::default();
        let mut buf = [0u8; 1024];
        while let Ok((n, src)) = self.socket.recv_from(&mut buf) {
            let pkt = &buf[..n];
            if let Some((dr, val)) = decode_xplane_dref_packet(pkt) {
                ev.dataref_writes.push((dr, val));
            } else if let Some(cmd) = decode_xplane_cmnd_packet(pkt) {
                ev.commands.push(cmd);
            } else if let Some(req) = decode_xplane_rref_request(pkt) {
                self.rref_subs
                    .retain(|(a, r)| !(*a == src && r.sender_id == req.sender_id));
                if req.freq_hz > 0 {
                    self.rref_subs.push((src, req));
                }
            }
        }
        ev
    }

    /// Send subscribed `RREF` replies using the provided DataRef lookup closure.
    pub fn send_rref_updates<F: Fn(&str) -> f32>(&self, get_dr: F) {
        if self.rref_subs.is_empty() {
            return;
        }
        let mut by_peer: HashMap<SocketAddr, Vec<(i32, f32)>> = HashMap::new();
        for (addr, req) in &self.rref_subs {
            by_peer
                .entry(*addr)
                .or_default()
                .push((req.sender_id, get_dr(&req.dataref)));
        }
        for (addr, entries) in by_peer {
            let pkt = encode_xplane_rref_response(&entries);
            let _ = self.socket.send_to(&pkt, addr);
        }
    }

    /// Broadcast ForeFlight / SkyDemon / Little Navmap `XGPS` & `XATT` sentences at 2 Hz.
    #[allow(clippy::too_many_arguments)]
    pub fn send_foreflight_efb(
        &mut self,
        lon_deg: f64,
        lat_deg: f64,
        alt_msl_m: f32,
        track_deg: f32,
        gs_mps: f32,
        hdg_deg: f32,
        pitch_deg: f32,
        roll_deg: f32,
    ) {
        if self.last_efb_tx.elapsed() < Duration::from_millis(500) {
            return;
        }
        self.last_efb_tx = Instant::now();
        if let Some(target) = self.foreflight_target {
            let gps = encode_foreflight_xgps(lon_deg, lat_deg, alt_msl_m, track_deg, gs_mps);
            let att = encode_foreflight_xatt(hdg_deg, pitch_deg, roll_deg);
            let _ = self.socket.send_to(gps.as_bytes(), target);
            let _ = self.socket.send_to(att.as_bytes(), target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udp_multiplayer_loopback_roundtrip() {
        let pkt = encode_packet(
            "OXPL2",
            Vec3::new(120.5, 45.0, -300.0),
            Quat::from_rotation_y(0.5),
            74.2,
            180.0,
        );
        let decoded = decode_packet(&pkt).expect("decode OXPL packet");
        assert_eq!(decoded.callsign, "OXPL2");
        assert!((decoded.position_m.x - 120.5).abs() < 1e-3);
        assert!((decoded.ias_kts - 74.2).abs() < 1e-3);
    }

    #[test]
    fn xplane_udp_data_and_rref_protocol() {
        let data_pkt = encode_xplane_data_packet(&[
            (3, [120.0, 122.0, 125.0, 125.0, 0.0, 0.0, 0.0, 0.0]),
            (17, [5.2, -12.4, 160.0, 160.0, 0.0, 0.0, 0.0, 0.0]),
            (20, [47.449, -122.309, 433.0, 433.0, 0.0, 0.0, 0.0, 0.0]),
        ]);
        assert_eq!(&data_pkt[0..5], b"DATA\0");
        assert_eq!(data_pkt.len(), 5 + 3 * 36);
        let ias = f32::from_le_bytes(data_pkt[9..13].try_into().unwrap());
        assert!((ias - 120.0).abs() < 1e-4);

        let mut req_pkt = vec![0u8; 413];
        req_pkt[0..5].copy_from_slice(b"RREF\0");
        req_pkt[5..9].copy_from_slice(&10i32.to_le_bytes());
        req_pkt[9..13].copy_from_slice(&42i32.to_le_bytes());
        let name = b"sim/flightmodel/position/indicated_airspeed";
        req_pkt[13..13 + name.len()].copy_from_slice(name);
        let req = decode_xplane_rref_request(&req_pkt).expect("decode RREF");
        assert_eq!(req.freq_hz, 10);
        assert_eq!(req.sender_id, 42);
        assert_eq!(req.dataref, "sim/flightmodel/position/indicated_airspeed");

        let resp = encode_xplane_rref_response(&[(42, 138.5)]);
        assert_eq!(&resp[0..5], b"RREF\0");
        assert_eq!(resp.len(), 13);
        let val = f32::from_le_bytes(resp[9..13].try_into().unwrap());
        assert!((val - 138.5).abs() < 1e-4);
    }

    #[test]
    fn xplane_udp_dref_cmnd_and_foreflight_broadcast() {
        let dref_pkt = encode_xplane_dref_packet("sim/cockpit/autopilot/heading_mag", 275.0);
        assert_eq!(dref_pkt.len(), 509);
        let (dr, v) = decode_xplane_dref_packet(&dref_pkt).expect("decode DREF");
        assert_eq!(dr, "sim/cockpit/autopilot/heading_mag");
        assert!((v - 275.0).abs() < 1e-4);

        let cmnd_pkt = encode_xplane_cmnd_packet("sim/flight_controls/landing_gear_toggle");
        let cmd = decode_xplane_cmnd_packet(&cmnd_pkt).expect("decode CMND");
        assert_eq!(cmd, "sim/flight_controls/landing_gear_toggle");

        let xgps = encode_foreflight_xgps(-122.309, 47.449, 132.0, 160.0, 72.5);
        assert!(xgps.starts_with("XGPSOpenXPlane,-122.309000,47.449000,132.0,160.0,72.5"));
        let xatt = encode_foreflight_xatt(160.0, 4.5, -12.0);
        assert_eq!(xatt, "XATTOpenXPlane,160.0,4.5,-12.0");
    }

    #[test]
    fn xplane_udp_bridge_dref_cmnd_and_rref_loopback() {
        let mut bridge = XplaneUdpBridge::bind("127.0.0.1:0").expect("bind bridge");
        let addr = bridge.local_addr().unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client
            .send_to(&encode_xplane_dref_packet("sim/cockpit/autopilot/altitude", 12000.0), addr)
            .unwrap();
        client
            .send_to(&encode_xplane_cmnd_packet("sim/autopilot/heading"), addr)
            .unwrap();
        std::thread::sleep(Duration::from_millis(10));
        let ev = bridge.poll();
        assert_eq!(ev.dataref_writes.len(), 1);
        assert_eq!(ev.dataref_writes[0].0, "sim/cockpit/autopilot/altitude");
        assert!((ev.dataref_writes[0].1 - 12000.0).abs() < 1e-2);
        assert_eq!(ev.commands, vec!["sim/autopilot/heading".to_string()]);
    }
}
