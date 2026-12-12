//! LAN IP detection via Windows GetAdaptersAddresses + adapter classification
//! (ignores VPN tunnels and virtual interfaces so physical LAN IPs win).

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterCandidate {
    pub ip: Ipv4Addr,
    pub if_type: u32,
    pub name: String,
    pub desc: String,
    pub has_gateway: bool,
}

const VIRTUAL_KEYWORDS: &[&str] = &[
    "vpn",
    "tun",
    "tap",
    "wintun",
    "wireguard",
    "tailscale",
    "zerotier",
    "virtual",
    "vethernet",
    "hyper-v",
    "vmware",
    "vbox",
    "sing-",
    "clash",
    "xray",
    "radmin",
    "hamachi",
    "nordlynx",
    "amnezia",
    "outline",
    "nekoray",
    "mihomo",
];

pub fn is_private_lan(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 10
        || (o[0] == 192 && o[1] == 168)
        || (o[0] == 172 && (16..=31).contains(&o[1]))
}

pub fn is_ignored_link_local(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_unspecified()
        || (o[0] == 169 && o[1] == 254)
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
}

pub fn is_virtual_or_vpn(cand: &AdapterCandidate) -> bool {
    // IF_TYPE_ETHERNET_CSMACD = 6, IF_TYPE_IEEE80211 = 71
    if cand.if_type != 0 && cand.if_type != 6 && cand.if_type != 71 {
        return true;
    }
    let hay = format!("{} {}", cand.name, cand.desc).to_ascii_lowercase();
    VIRTUAL_KEYWORDS.iter().any(|kw| hay.contains(kw))
}

fn score_adapter(cand: &AdapterCandidate, routed_ip: Option<Ipv4Addr>) -> i32 {
    let mut score = 0i32;
    if !is_virtual_or_vpn(cand) {
        score += 1000;
    }
    if is_private_lan(cand.ip) {
        score += 200;
        let o = cand.ip.octets();
        if o[0] == 192 && o[1] == 168 {
            score += 40;
        } else if o[0] == 172 {
            score += 20;
        }
    }
    if cand.has_gateway {
        score += 50;
    }
    if cand.if_type == 6 {
        score += 15; // Wired Ethernet slightly preferred over Wi-Fi if both active
    } else if cand.if_type == 71 {
        score += 10;
    }
    if routed_ip == Some(cand.ip) && !is_virtual_or_vpn(cand) {
        score += 60;
    }
    score
}

pub fn select_best_lan_ip(adapters: &[AdapterCandidate], routed_ip: Option<Ipv4Addr>) -> Ipv4Addr {
    if adapters.is_empty() {
        return routed_ip.unwrap_or_else(|| Ipv4Addr::new(127, 0, 0, 1));
    }
    adapters
        .iter()
        .max_by_key(|c| score_adapter(c, routed_ip))
        .map(|c| c.ip)
        .unwrap_or_else(|| Ipv4Addr::new(127, 0, 0, 1))
}

/// Probes the OS routing table to find the outbound IPv4 address.
pub fn probe_routed_ip() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:53").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !is_ignored_link_local(v4) => Some(v4),
        _ => None,
    }
}

pub fn has_wired_ethernet() -> bool {
    #[cfg(windows)]
    {
        win32_adapter_candidates().into_iter().any(|c| {
            !is_virtual_or_vpn(&c) && c.if_type == 6 && c.has_gateway
        })
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Enumerates active non-loopback IPv4 addresses sorted with physical LAN adapters first.
pub fn list_local_ipv4s() -> Vec<Ipv4Addr> {
    let routed = probe_routed_ip();
    #[cfg(windows)]
    {
        let mut cands = win32_adapter_candidates();
        if !cands.is_empty() {
            cands.sort_by(|a, b| score_adapter(b, routed).cmp(&score_adapter(a, routed)));
            let mut ips = Vec::new();
            for c in cands {
                if !ips.contains(&c.ip) {
                    ips.push(c.ip);
                }
            }
            return ips;
        }
    }
    routed.into_iter().collect()
}

pub fn detect_lan_ip() -> String {
    let routed = probe_routed_ip();
    #[cfg(windows)]
    {
        let cands = win32_adapter_candidates();
        if !cands.is_empty() {
            return select_best_lan_ip(&cands, routed).to_string();
        }
    }
    routed
        .filter(|&ip| is_private_lan(ip))
        .or(routed)
        .map(|ip| ip.to_string())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

#[cfg(windows)]
fn win32_adapter_candidates() -> Vec<AdapterCandidate> {
    use std::ffi::c_void;

    const AF_INET: u32 = 2;
    const GAA_FLAG_INCLUDE_GATEWAYS: u32 = 0x0080;
    const IF_OPER_STATUS_UP: i32 = 1;
    const ERROR_BUFFER_OVERFLOW: u32 = 111;

    #[repr(C)]
    struct SockAddrIn {
        sin_family: u16,
        sin_port: u16,
        sin_addr: [u8; 4],
        sin_zero: [u8; 8],
    }

    #[repr(C)]
    struct SocketAddress {
        lp_sockaddr: *const SockAddrIn,
        i_sockaddr_length: i32,
    }

    #[repr(C)]
    struct IpAdapterUnicastAddress {
        length: u32,
        flags: u32,
        next: *const IpAdapterUnicastAddress,
        address: SocketAddress,
    }

    #[repr(C)]
    struct IpAdapterAddresses {
        length: u32,
        if_index: u32,
        next: *const IpAdapterAddresses,
        adapter_name: *const u8,
        first_unicast_address: *const IpAdapterUnicastAddress,
        first_anycast_address: *const c_void,
        first_multicast_address: *const c_void,
        first_dns_server_address: *const c_void,
        dns_suffix: *const u16,
        description: *const u16,
        friendly_name: *const u16,
        physical_address: [u8; 8],
        physical_address_length: u32,
        flags: u32,
        mtu: u32,
        if_type: u32,
        oper_status: i32,
        ipv6_if_index: u32,
        zone_indices: [u32; 16],
        first_prefix: *const c_void,
        transmit_link_speed: u64,
        receive_link_speed: u64,
        first_wins_server_address: *const c_void,
        first_gateway_address: *const c_void,
    }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetAdaptersAddresses(
            family: u32,
            flags: u32,
            reserved: *mut c_void,
            adapter_addresses: *mut IpAdapterAddresses,
            size_pointer: *mut u32,
        ) -> u32;
    }

    unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 && len < 512 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }

    let mut out = Vec::new();
    unsafe {
        let mut size: u32 = 16384;
        let mut buf: Vec<u8> = vec![0u8; size as usize];
        let mut ret = GetAdaptersAddresses(
            AF_INET,
            GAA_FLAG_INCLUDE_GATEWAYS,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut IpAdapterAddresses,
            &mut size,
        );
        if ret == ERROR_BUFFER_OVERFLOW {
            buf.resize(size as usize, 0);
            ret = GetAdaptersAddresses(
                AF_INET,
                GAA_FLAG_INCLUDE_GATEWAYS,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut IpAdapterAddresses,
                &mut size,
            );
        }
        if ret != 0 {
            return out;
        }

        let mut cur = buf.as_ptr() as *const IpAdapterAddresses;
        while !cur.is_null() {
            let a = &*cur;
            if a.oper_status == IF_OPER_STATUS_UP {
                let name = wide_ptr_to_string(a.friendly_name);
                let desc = wide_ptr_to_string(a.description);
                let has_gateway = !a.first_gateway_address.is_null();

                let mut uni = a.first_unicast_address;
                while !uni.is_null() {
                    let u = &*uni;
                    if !u.address.lp_sockaddr.is_null() {
                        let sa = &*u.address.lp_sockaddr;
                        if sa.sin_family as u32 == AF_INET {
                            let ip = Ipv4Addr::new(
                                sa.sin_addr[0],
                                sa.sin_addr[1],
                                sa.sin_addr[2],
                                sa.sin_addr[3],
                            );
                            if !is_ignored_link_local(ip) {
                                out.push(AdapterCandidate {
                                    ip,
                                    if_type: a.if_type,
                                    name: name.clone(),
                                    desc: desc.clone(),
                                    has_gateway,
                                });
                            }
                        }
                    }
                    uni = u.next;
                }
            }
            cur = a.next;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_private_lan_ranges() {
        assert!(is_private_lan(Ipv4Addr::new(192, 168, 1, 50)));
        assert!(is_private_lan(Ipv4Addr::new(10, 0, 0, 5)));
        assert!(is_private_lan(Ipv4Addr::new(172, 16, 0, 1)));
        assert!(is_private_lan(Ipv4Addr::new(172, 31, 255, 2)));
        assert!(!is_private_lan(Ipv4Addr::new(172, 15, 0, 1)));
        assert!(!is_private_lan(Ipv4Addr::new(8, 8, 8, 8)));
    }

    #[test]
    fn prefers_physical_ethernet_over_active_vpn_tunnel() {
        let vpn = AdapterCandidate {
            ip: Ipv4Addr::new(10, 10, 0, 1),
            if_type: 53,
            name: "NeuroVPN".to_string(),
            desc: "sing-tun Tunnel".to_string(),
            has_gateway: true,
        };
        let eth = AdapterCandidate {
            ip: Ipv4Addr::new(192, 168, 1, 3),
            if_type: 6,
            name: "Ethernet 2".to_string(),
            desc: "ASIX USB to Gigabit Ethernet Family Adapter".to_string(),
            has_gateway: true,
        };
        assert_eq!(
            select_best_lan_ip(&[vpn, eth], Some(Ipv4Addr::new(10, 10, 0, 1))),
            Ipv4Addr::new(192, 168, 1, 3)
        );
    }

    #[test]
    fn wired_ethernet_helper_matches_physical_ethernet_only() {
        let wifi = AdapterCandidate {
            ip: Ipv4Addr::new(192, 168, 1, 5),
            if_type: 71,
            name: "Wi-Fi".to_string(),
            desc: "Intel Wireless".to_string(),
            has_gateway: true,
        };
        let wired = AdapterCandidate {
            ip: Ipv4Addr::new(192, 168, 1, 3),
            if_type: 6,
            name: "Ethernet 2".to_string(),
            desc: "Realtek PCIe".to_string(),
            has_gateway: true,
        };
        assert!(is_virtual_or_vpn(&wifi) == false && wifi.if_type != 6);
        assert!(!is_virtual_or_vpn(&wired) && wired.if_type == 6 && wired.has_gateway);
    }

    #[cfg(windows)]
    #[test]
    fn live_windows_adapter_enumeration_succeeds() {
        let cands = win32_adapter_candidates();
        assert!(!cands.is_empty(), "expected active IPv4 adapters");
    }
}
