//! Passive IPv4 UDP sniffer (Windows raw sockets, needs Administrator).
//! Only reads Photon packets on ports 5055/5056/5058 and hands them to the parser.
//! Nothing is sent, injected or modified, and no Npcap is required.

use crate::log;
use crate::photon::PhotonParser;
use crate::tracker::Tracker;
use socket2::{Domain, Protocol, Socket, Type};
use std::mem::MaybeUninit;
use std::net::{IpAddr, SocketAddr};
use std::os::windows::io::AsRawSocket;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PORTS: [u16; 3] = [5055, 5056, 5058];
const SIO_RCVALL: u32 = 0x9800_0001;

pub struct Capture {
    stop: Arc<AtomicBool>,
    pub sources: usize,
    /// Unix time of the last Photon packet seen (0 = never).
    pub last_packet: Arc<AtomicI64>,
    /// Game server seen sending Photon packets: (region name, ip).
    pub server: Arc<Mutex<Option<(String, String)>>>,
}

const SERVERS: [(&str, &[&str]); 3] = [
    ("Americas", &["5.188.125.", "85.234.70."]),
    ("Asia", &["5.45.187."]),
    ("Europe", &["193.169.238."]),
];

fn region(ip: &str) -> String {
    SERVERS
        .iter()
        .find(|(_, prefixes)| prefixes.iter().any(|p| ip.starts_with(p)))
        .map(|(name, _)| name.to_string())
        .unwrap_or_else(|| "Unknown region".to_string())
}

fn open(ip: std::net::Ipv4Addr) -> std::io::Result<Socket> {
    let s = Socket::new(Domain::IPV4, Type::RAW, Some(Protocol::from(0)))?;
    s.bind(&SocketAddr::new(IpAddr::V4(ip), 0).into())?;
    let on: u32 = 1;
    let mut ret: u32 = 0;
    // SAFETY: valid socket handle and buffers for the duration of the call.
    let rc = unsafe {
        windows_sys::Win32::Networking::WinSock::WSAIoctl(
            s.as_raw_socket() as usize,
            SIO_RCVALL,
            &on as *const u32 as *const _,
            4,
            std::ptr::null_mut(),
            0,
            &mut ret,
            std::ptr::null_mut(),
            None,
        )
    };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    s.set_read_timeout(Some(Duration::from_millis(500)))?;
    Ok(s)
}

impl Capture {
    pub fn start(tracker: Arc<Mutex<Tracker>>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let last_packet = Arc::new(AtomicI64::new(0));
        let server = Arc::new(Mutex::new(None));
        let mut sources = 0;

        let ips: Vec<_> = if_addrs::get_if_addrs()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !i.is_loopback())
            .filter_map(|i| match i.ip() {
                IpAddr::V4(v4) => Some(v4),
                _ => None,
            })
            .collect();

        for ip in ips {
            let Ok(sock) = open(ip) else { continue };
            sources += 1;
            let (stop, tracker, last, srv) = (stop.clone(), tracker.clone(), last_packet.clone(), server.clone());
            std::thread::spawn(move || run(sock, stop, tracker, last, srv));
        }
        if sources == 0 {
            log::warn("Capture: no network adapter could be opened - run as Administrator");
        } else {
            log::info(format!("Capture started on {sources} adapter(s)"));
        }
        Self { stop, sources, last_packet, server }
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run(
    sock: Socket,
    stop: Arc<AtomicBool>,
    tracker: Arc<Mutex<Tracker>>,
    last: Arc<AtomicI64>,
    server: Arc<Mutex<Option<(String, String)>>>,
) {
    let mut parser = PhotonParser::default();
    let mut buf = [MaybeUninit::<u8>::uninit(); 65536];
    while !stop.load(Ordering::Relaxed) {
        let n = match sock.recv(&mut buf) {
            Ok(n) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        };
        // SAFETY: recv initialised the first n bytes.
        let frame = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n) };
        let Some((payload, src_ip, from_server)) = udp_payload(frame) else { continue };
        if from_server {
            let ip = src_ip.to_string();
            if let Ok(mut sv) = server.lock() {
                // the game talks to several servers of one region at once (e.g. .210 and .242):
                // only a change of REGION counts, otherwise the log and the badge flip on every packet
                let r = region(&ip);
                if sv.as_ref().map(|(name, _)| name != &r).unwrap_or(true) {
                    log::info(format!("Game server detected: {r} ({ip})"));
                    *sv = Some((r, ip));
                }
            }
        }

        let now = chrono::Utc::now().timestamp();
        last.store(now, Ordering::Relaxed);
        let step = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut msgs = Vec::new();
            parser.receive(payload, &mut |m| msgs.push(m));
            let mut t = tracker.lock().unwrap_or_else(|e| e.into_inner());
            t.touch(now);
            for m in &msgs {
                t.handle(now, m);
            }
        }));
        if step.is_err() {
            // a damaged packet or an unexpected game message: log it, start the parser fresh and carry on
            log::error("Capture: a packet could not be processed (skipped)");
            parser = PhotonParser::default();
        }
    }
}

/// Extracts the UDP payload of an IPv4 frame if it is on a Photon port.
fn udp_payload(f: &[u8]) -> Option<(&[u8], std::net::Ipv4Addr, bool)> {
    if f.len() < 28 || f[0] >> 4 != 4 || f[9] != 17 {
        return None;
    }
    let ihl = (f[0] & 0x0F) as usize * 4;
    if ihl < 20 || f.len() < ihl + 8 {
        return None;
    }
    let flags = u16::from_be_bytes([f[6], f[7]]);
    if flags & 0x2000 != 0 || flags & 0x1FFF != 0 {
        return None; // IP fragments unsupported
    }
    let src = u16::from_be_bytes([f[ihl], f[ihl + 1]]);
    let dst = u16::from_be_bytes([f[ihl + 2], f[ihl + 3]]);
    if !PORTS.contains(&src) && !PORTS.contains(&dst) {
        return None;
    }
    let udp_len = u16::from_be_bytes([f[ihl + 4], f[ihl + 5]]) as usize;
    let len = (f.len() - ihl - 8).min(udp_len.saturating_sub(8));
    if len == 0 {
        return None;
    }
    let ip = std::net::Ipv4Addr::new(f[12], f[13], f[14], f[15]);
    Some((&f[ihl + 8..ihl + 8 + len], ip, PORTS.contains(&src)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_udp_payload_on_photon_port() {
        let mut f = vec![0x45, 0, 0, 0, 0, 0, 0, 0, 64, 17, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        f.extend_from_slice(&[0x13, 0xC0, 0x30, 0x39, 0, 11, 0, 0]); // 5056 -> 12345, len 11
        f.extend_from_slice(&[9, 9, 9]);
        let (p, ip, from_server) = udp_payload(&f).unwrap();
        assert_eq!(p, &[9u8, 9, 9][..]);
        assert_eq!(ip.to_string(), "1.2.3.4");
        assert!(from_server);
        assert_eq!(region("193.169.238.5"), "Europe");
        f[20] = 0;
        f[21] = 80; // src port 80, dst 12345 -> not photon
        assert!(udp_payload(&f).is_none());
    }
}
