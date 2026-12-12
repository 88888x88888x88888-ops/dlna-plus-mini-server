//! Native UDP multicast SSDP server (239.255.255.250:1900) for DLNA/UPnP TV discovery.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};

const SSDP_MULTICAST: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
const SSDP_PORT: u16 = 1900;

const SEARCH_TARGETS: [&str; 4] = [
    "upnp:rootdevice",
    "urn:schemas-upnp-org:device:MediaServer:1",
    "urn:schemas-upnp-org:service:ContentDirectory:1",
    "urn:schemas-upnp-org:service:ConnectionManager:1",
];

#[cfg(windows)]
fn bind_ssdp_socket(lan_ip: Ipv4Addr) -> std::io::Result<UdpSocket> {
    use std::os::windows::io::{AsRawSocket, FromRawSocket};

    #[link(name = "ws2_32")]
    extern "system" {
        fn socket(af: i32, kind: i32, proto: i32) -> usize;
        fn setsockopt(s: usize, level: i32, optname: i32, optval: *const i8, optlen: i32) -> i32;
        fn bind(s: usize, name: *const SockAddrIn, namelen: i32) -> i32;
        fn closesocket(s: usize) -> i32;
    }

    #[repr(C)]
    struct SockAddrIn {
        sin_family: i16,
        sin_port: u16,
        sin_addr: u32,
        sin_zero: [u8; 8],
    }

    unsafe {
        let raw = socket(2, 2, 17); // AF_INET, SOCK_DGRAM, IPPROTO_UDP
        if raw == usize::MAX {
            return Err(std::io::Error::last_os_error());
        }
        let reuse: i32 = 1;
        setsockopt(
            raw,
            0xFFFF, // SOL_SOCKET
            0x0004, // SO_REUSEADDR
            &reuse as *const i32 as *const i8,
            4,
        );
        let addr = SockAddrIn {
            sin_family: 2,
            sin_port: SSDP_PORT.to_be(),
            sin_addr: 0, // INADDR_ANY
            sin_zero: [0; 8],
        };
        if bind(raw, &addr, std::mem::size_of::<SockAddrIn>() as i32) != 0 {
            let err = std::io::Error::last_os_error();
            closesocket(raw);
            return Err(err);
        }
        let sock = UdpSocket::from_raw_socket(raw as u64);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(400)));
        let _ = sock.join_multicast_v4(&SSDP_MULTICAST, &lan_ip);
        let _ = sock.join_multicast_v4(&SSDP_MULTICAST, &Ipv4Addr::UNSPECIFIED);
        let _ = sock.as_raw_socket();
        Ok(sock)
    }
}

#[cfg(not(windows))]
fn bind_ssdp_socket(lan_ip: Ipv4Addr) -> std::io::Result<UdpSocket> {
    let sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, SSDP_PORT))?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = sock.join_multicast_v4(&SSDP_MULTICAST, &lan_ip);
    Ok(sock)
}

pub fn spawn_ssdp_loop(
    uuid: String,
    dlna_port: u16,
    lan_ip_lock: Arc<RwLock<String>>,
    dlna_running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let mut last_ip = lan_ip_lock.read().unwrap().clone();
        let parsed_ip = last_ip.parse::<Ipv4Addr>().unwrap_or(Ipv4Addr::UNSPECIFIED);
        let sock = match bind_ssdp_socket(parsed_ip) {
            Ok(s) => Some(s),
            Err(_) => UdpSocket::bind("0.0.0.0:0").ok(),
        };
        let mcast_dest = SocketAddrV4::new(SSDP_MULTICAST, SSDP_PORT);
        let mut last_alive = Instant::now() - Duration::from_secs(60);
        let mut was_running = false;
        let mut buf = [0u8; 2048];

        while !shutdown.load(Ordering::Relaxed) {
            let cur_ip = lan_ip_lock.read().unwrap().clone();
            if cur_ip != last_ip {
                last_ip = cur_ip.clone();
                if let Some(ref s) = sock {
                    let ip4 = cur_ip.parse::<Ipv4Addr>().unwrap_or(Ipv4Addr::UNSPECIFIED);
                    let _ = s.join_multicast_v4(&SSDP_MULTICAST, &ip4);
                }
            }

            let running = dlna_running.load(Ordering::Relaxed);
            let location = format!("http://{cur_ip}:{dlna_port}/dlna/description.xml");

            if running && !was_running {
                last_alive = Instant::now() - Duration::from_secs(60);
            } else if !running && was_running {
                if let Some(ref s) = sock {
                    send_byebye(s, mcast_dest, &uuid);
                }
            }
            was_running = running;

            if running && last_alive.elapsed() >= Duration::from_secs(30) {
                if let Some(ref s) = sock {
                    send_alive(s, mcast_dest, &location, &uuid);
                }
                last_alive = Instant::now();
            }

            if let Some(ref s) = sock {
                if let Ok((n, peer)) = s.recv_from(&mut buf) {
                    if running {
                        if let Ok(req_str) = std::str::from_utf8(&buf[..n]) {
                            if req_str.starts_with("M-SEARCH") {
                                handle_msearch(s, peer, req_str, &location, &uuid);
                            }
                        }
                    }
                }
            } else {
                thread::sleep(Duration::from_millis(400));
            }
        }

        if was_running {
            if let Some(ref s) = sock {
                send_byebye(s, mcast_dest, &uuid);
            }
        }
    });
}

fn send_alive(sock: &UdpSocket, dest: SocketAddrV4, location: &str, uuid: &str) {
    let mut targets: Vec<String> = SEARCH_TARGETS.iter().map(|s| s.to_string()).collect();
    targets.push(uuid.to_string());
    for st in targets {
        let usn = if st == uuid {
            uuid.to_string()
        } else {
            format!("{uuid}::{st}")
        };
        let pkt = format!(
            "NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: {location}\r\nNT: {st}\r\nNTS: ssdp:alive\r\nSERVER: Windows/10 UPnP/1.0 DLNAPlusMiniServer/1.0\r\nUSN: {usn}\r\n\r\n"
        );
        let _ = sock.send_to(pkt.as_bytes(), dest);
    }
}

fn send_byebye(sock: &UdpSocket, dest: SocketAddrV4, uuid: &str) {
    let mut targets: Vec<String> = SEARCH_TARGETS.iter().map(|s| s.to_string()).collect();
    targets.push(uuid.to_string());
    for st in targets {
        let usn = if st == uuid {
            uuid.to_string()
        } else {
            format!("{uuid}::{st}")
        };
        let pkt = format!(
            "NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nNT: {st}\r\nNTS: ssdp:byebye\r\nUSN: {usn}\r\n\r\n"
        );
        let _ = sock.send_to(pkt.as_bytes(), dest);
    }
}

fn handle_msearch(
    sock: &UdpSocket,
    peer: std::net::SocketAddr,
    req: &str,
    location: &str,
    uuid: &str,
) {
    let mut st_hdr = "";
    for line in req.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("ST") {
                st_hdr = v.trim();
                break;
            }
        }
    }
    if st_hdr.is_empty() {
        return;
    }

    let mut replies: Vec<String> = Vec::new();
    if st_hdr == "ssdp:all" {
        replies.push(uuid.to_string());
        for t in SEARCH_TARGETS {
            replies.push(t.to_string());
        }
    } else if st_hdr == uuid || SEARCH_TARGETS.contains(&st_hdr) {
        replies.push(st_hdr.to_string());
    }

    for st in replies {
        let usn = if st == uuid {
            uuid.to_string()
        } else {
            format!("{uuid}::{st}")
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nEXT:\r\nLOCATION: {location}\r\nSERVER: Windows/10 UPnP/1.0 DLNAPlusMiniServer/1.0\r\nST: {st}\r\nUSN: {usn}\r\n\r\n"
        );
        let _ = sock.send_to(resp.as_bytes(), peer);
    }
}
