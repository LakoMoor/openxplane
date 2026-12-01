//! Native UDP multiplayer networking (`OXPL` v1 binary protocol) for OpenXPlane.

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
}
