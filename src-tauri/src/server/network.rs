//! LAN interface selection and directed-broadcast discovery targets.
//!
//! Windows is the primary target: `GetAdaptersAddresses` gives the adapter
//! name, type, status, gateway, metric and on-link prefix in one call. The
//! selection rules below deliberately ignore virtual adapters (VPN, Hyper-V,
//! VirtualBox, WSL, Tailscale, Radmin, WARP and similar), because their lower
//! route metric used to steal the limited broadcast that carried the beacon.

use std::net::{IpAddr, Ipv4Addr};

pub const LIMITED_BROADCAST: Ipv4Addr = Ipv4Addr::BROADCAST;

const IF_TYPE_PPP: u32 = 23;
const IF_TYPE_LOOPBACK: u32 = 24;
const IF_TYPE_SLIP: u32 = 28;
const IF_TYPE_TUNNEL: u32 = 131;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanInterface {
    pub name: String,
    pub description: String,
    pub ip: Ipv4Addr,
    pub prefix_len: u8,
    pub gateway: Option<Ipv4Addr>,
    pub if_type: u32,
    pub metric: u32,
    pub is_up: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeaconTarget {
    pub source_ip: Ipv4Addr,
    pub destination: Ipv4Addr,
    pub interface_name: String,
    /// True when the destination is 255.255.255.255 because no subnet mask
    /// is available (manual IP that is not assigned to a local adapter).
    pub limited_broadcast: bool,
}

/// RFC1918 ranges plus the usual LAN checks. APIPA, loopback and multicast
/// addresses never qualify.
pub fn is_lan_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_private() && is_usable_unicast(ip)
}

pub fn is_usable_unicast(ip: Ipv4Addr) -> bool {
    !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_unspecified()
        && !ip.is_broadcast()
        && !ip.is_multicast()
}

pub fn is_virtual_interface_name(name: &str) -> bool {
    let n = name.to_lowercase();
    const MARKERS: &[&str] = &[
        "virtual",
        "vethernet",
        "vmware",
        "virtualbox",
        "vbox",
        "docker",
        "br-",
        "veth",
        "tailscale",
        "wireguard",
        "wintun",
        "tun",
        "tap",
        "wsl",
        "hyper-v",
        "loopback",
        "utun",
        "zerotier",
        "radmin",
        "warp",
        "cloudflare",
        "openvpn",
        "vpn",
        "pptp",
        "l2tp",
        "sstp",
        "ikev2",
        "hamachi",
        "nordlynx",
        "softether",
        "teredo",
        "isatap",
        "6to4",
        "wi-fi direct",
        "local area connection*",
        "bluetooth",
    ];
    MARKERS.iter().any(|marker| n.contains(marker))
}

pub fn is_virtual_interface(interface: &LanInterface) -> bool {
    is_virtual_interface_name(&interface.name)
        || is_virtual_interface_name(&interface.description)
        || matches!(
            interface.if_type,
            IF_TYPE_PPP | IF_TYPE_LOOPBACK | IF_TYPE_SLIP | IF_TYPE_TUNNEL
        )
}

pub fn is_qualifying_interface(interface: &LanInterface) -> bool {
    interface.is_up
        && is_usable_unicast(interface.ip)
        && (1..=30).contains(&interface.prefix_len)
        && !is_virtual_interface(interface)
}

pub fn netmask_from_prefix(prefix_len: u8) -> Option<Ipv4Addr> {
    if prefix_len > 32 {
        return None;
    }
    let mask = if prefix_len == 0 {
        0
    } else {
        u32::MAX << (32 - u32::from(prefix_len))
    };
    Some(Ipv4Addr::from(mask))
}

/// Directed (subnet) broadcast, for example 192.168.0.255 for a /24.
/// /31 and /32 have no broadcast address.
pub fn directed_broadcast(ip: Ipv4Addr, prefix_len: u8) -> Option<Ipv4Addr> {
    if prefix_len == 0 || prefix_len > 30 {
        return None;
    }
    let mask = u32::from(netmask_from_prefix(prefix_len)?);
    Some(Ipv4Addr::from(u32::from(ip) | !mask))
}

fn same_subnet(a: Ipv4Addr, b: Ipv4Addr, prefix_len: u8) -> bool {
    let Some(mask) = netmask_from_prefix(prefix_len) else {
        return false;
    };
    let mask = u32::from(mask);
    (u32::from(a) & mask) == (u32::from(b) & mask)
}

fn interface_sort_key(interface: &LanInterface) -> (u8, u32, u32) {
    (
        u8::from(!is_lan_ipv4(interface.ip)),
        interface.metric,
        u32::from(interface.ip),
    )
}

/// Every qualifying interface gets one directed-broadcast target. VPN and
/// virtual adapters are filtered out even when their metric is lower.
pub fn select_beacon_targets(
    interfaces: &[LanInterface],
    manual_ip: Option<Ipv4Addr>,
) -> Vec<BeaconTarget> {
    if let Some(ip) = manual_ip {
        if let Some(interface) = interfaces
            .iter()
            .filter(|interface| interface.ip == ip && interface.is_up)
            .min_by_key(|interface| interface.metric)
        {
            let destination =
                directed_broadcast(ip, interface.prefix_len).unwrap_or(LIMITED_BROADCAST);
            return vec![BeaconTarget {
                source_ip: ip,
                destination,
                interface_name: interface.name.clone(),
                limited_broadcast: destination == LIMITED_BROADCAST,
            }];
        }
        // The user explicitly forced this address. The sender binds to it, so
        // Windows reports a clear bind error when it is not assigned locally.
        return vec![BeaconTarget {
            source_ip: ip,
            destination: LIMITED_BROADCAST,
            interface_name: "manual".to_string(),
            limited_broadcast: true,
        }];
    }

    let mut targets: Vec<BeaconTarget> = interfaces
        .iter()
        .filter(|interface| is_qualifying_interface(interface))
        .filter_map(|interface| {
            Some(BeaconTarget {
                source_ip: interface.ip,
                destination: directed_broadcast(interface.ip, interface.prefix_len)?,
                interface_name: interface.name.clone(),
                limited_broadcast: false,
            })
        })
        .collect();
    targets.sort_by_key(|target| (u8::from(!is_lan_ipv4(target.source_ip)), target.source_ip));
    targets.dedup_by_key(|target| target.source_ip);
    targets
}

/// IP shown in the QR code and reported by `/api/status`. It is always the
/// address of a qualifying interface, so the beacon actually sends from it.
pub fn find_active_ip(
    interfaces: &[LanInterface],
    manual_ip: Option<Ipv4Addr>,
) -> Option<Ipv4Addr> {
    if let Some(ip) = manual_ip {
        return Some(ip);
    }
    let mut qualifying: Vec<&LanInterface> = interfaces
        .iter()
        .filter(|interface| is_qualifying_interface(interface))
        .collect();
    qualifying.sort_by_key(|interface| interface_sort_key(interface));
    qualifying.first().map(|interface| interface.ip)
}

pub fn interface_summary(interface: &LanInterface) -> String {
    format!(
        "{} {}/{}",
        interface.name, interface.ip, interface.prefix_len
    )
}

/// All local IPv4 addresses, including virtual adapters. Discovery must treat
/// every address owned by this machine as "self", otherwise a beacon leaving
/// another local adapter could appear as a remote device.
pub fn list_all_local_ipv4s() -> Vec<String> {
    let mut ips = Vec::new();
    for interface in enumerate_interfaces() {
        if !is_usable_unicast(interface.ip) {
            continue;
        }
        let ip = interface.ip.to_string();
        if !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    if ips.is_empty()
        && let Ok(adapters) = local_ip_address::list_afinet_netifas()
    {
        for (_, ip) in adapters {
            if let IpAddr::V4(v4) = ip
                && is_usable_unicast(v4)
            {
                let text = v4.to_string();
                if !ips.contains(&text) {
                    ips.push(text);
                }
            }
        }
    }
    ips
}

pub fn list_lan_interfaces() -> Vec<LanInterface> {
    let mut interfaces: Vec<LanInterface> = enumerate_interfaces()
        .into_iter()
        .filter(is_qualifying_interface)
        .collect();
    interfaces.sort_by_key(interface_sort_key);
    let mut seen = std::collections::HashSet::new();
    interfaces.retain(|interface| seen.insert(interface.ip));
    interfaces
}

#[cfg(windows)]
fn enumerate_interfaces() -> Vec<LanInterface> {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
        IP_ADAPTER_GATEWAY_ADDRESS_LH, IP_ADAPTER_UNICAST_ADDRESS_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET, AF_UNSPEC, SOCKADDR_IN, SOCKET_ADDRESS,
    };

    unsafe fn wide_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while unsafe { *ptr.add(len) } != 0 {
            len += 1;
        }
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        String::from_utf16_lossy(slice)
    }

    unsafe fn sockaddr_ipv4(address: SOCKET_ADDRESS) -> Option<Ipv4Addr> {
        if address.lpSockaddr.is_null()
            || (address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>()
        {
            return None;
        }
        let sockaddr = unsafe { &*(address.lpSockaddr as *const SOCKADDR_IN) };
        if sockaddr.sin_family != AF_INET {
            return None;
        }
        Some(Ipv4Addr::from(
            unsafe { sockaddr.sin_addr.S_un.S_addr }.to_ne_bytes(),
        ))
    }

    unsafe fn first_gateway(mut ptr: *mut IP_ADAPTER_GATEWAY_ADDRESS_LH) -> Option<Ipv4Addr> {
        while !ptr.is_null() {
            let gateway = unsafe { &*ptr };
            if let Some(ip) = unsafe { sockaddr_ipv4(gateway.Address) } {
                return Some(ip);
            }
            ptr = gateway.Next;
        }
        None
    }

    let flags = GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER
        | GAA_FLAG_INCLUDE_GATEWAYS;
    let mut size: u32 = 16 * 1024;
    let mut buffer: Vec<usize> = Vec::new();
    let result = loop {
        let words = (size as usize).div_ceil(size_of::<usize>());
        buffer.resize(words.max(1), 0);
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                flags,
                std::ptr::null(),
                buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            )
        };
        if result != ERROR_BUFFER_OVERFLOW {
            break result;
        }
    };
    if result != NO_ERROR {
        return Vec::new();
    }

    let mut interfaces = Vec::new();
    let mut adapter = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
    while !adapter.is_null() {
        let adapter_ref = unsafe { &*adapter };
        let name = unsafe { wide_to_string(adapter_ref.FriendlyName) };
        let description = unsafe { wide_to_string(adapter_ref.Description) };
        let is_up = adapter_ref.OperStatus == IfOperStatusUp;
        let gateway = unsafe { first_gateway(adapter_ref.FirstGatewayAddress) };

        let mut unicast: *mut IP_ADAPTER_UNICAST_ADDRESS_LH = adapter_ref.FirstUnicastAddress;
        while !unicast.is_null() {
            let unicast_ref = unsafe { &*unicast };
            if let Some(ip) = unsafe { sockaddr_ipv4(unicast_ref.Address) } {
                let prefix_len = unicast_ref.OnLinkPrefixLength;
                let gateway = gateway.filter(|gateway| same_subnet(ip, *gateway, prefix_len));
                interfaces.push(LanInterface {
                    name: name.clone(),
                    description: description.clone(),
                    ip,
                    prefix_len,
                    gateway,
                    if_type: adapter_ref.IfType,
                    metric: adapter_ref.Ipv4Metric,
                    is_up,
                });
            }
            unicast = unicast_ref.Next;
        }

        adapter = adapter_ref.Next;
    }
    interfaces
}

#[cfg(not(windows))]
fn enumerate_interfaces() -> Vec<LanInterface> {
    let mut interfaces = Vec::new();
    if let Ok(adapters) = local_ip_address::list_afinet_netifas() {
        for (name, ip) in adapters {
            if let IpAddr::V4(v4) = ip {
                interfaces.push(LanInterface {
                    name: name.clone(),
                    description: name,
                    ip: v4,
                    prefix_len: 24,
                    gateway: None,
                    if_type: 0,
                    metric: 0,
                    is_up: true,
                });
            }
        }
    }
    interfaces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(name: &str, ip: &str, prefix_len: u8, metric: u32, if_type: u32) -> LanInterface {
        LanInterface {
            name: name.to_string(),
            description: name.to_string(),
            ip: ip.parse().expect("valid IPv4"),
            prefix_len,
            gateway: Some("192.168.0.1".parse().expect("valid gateway")),
            if_type,
            metric,
            is_up: true,
        }
    }

    #[test]
    fn subnet_broadcast_for_common_prefixes() {
        assert_eq!(
            directed_broadcast("192.168.1.10".parse().unwrap(), 24),
            Some("192.168.1.255".parse().unwrap())
        );
        assert_eq!(
            directed_broadcast("10.5.6.7".parse().unwrap(), 16),
            Some("10.5.255.255".parse().unwrap())
        );
        assert_eq!(
            directed_broadcast("192.168.2.10".parse().unwrap(), 23),
            Some("192.168.3.255".parse().unwrap())
        );
        assert_eq!(
            directed_broadcast("192.168.1.10".parse().unwrap(), 31),
            None
        );
        assert_eq!(
            directed_broadcast("192.168.1.10".parse().unwrap(), 32),
            None
        );
    }

    #[test]
    fn lan_ranges_reject_apipa_and_loopback() {
        assert!(is_lan_ipv4("192.168.0.10".parse().unwrap()));
        assert!(is_lan_ipv4("10.1.2.3".parse().unwrap()));
        assert!(is_lan_ipv4("172.16.0.1".parse().unwrap()));
        assert!(is_lan_ipv4("172.31.255.254".parse().unwrap()));
        assert!(!is_lan_ipv4("172.32.0.1".parse().unwrap()));
        assert!(!is_lan_ipv4("169.254.10.10".parse().unwrap()));
        assert!(!is_lan_ipv4("127.0.0.1".parse().unwrap()));
        assert!(!is_lan_ipv4("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn vpn_and_virtual_adapters_never_win_by_metric() {
        let interfaces = vec![
            interface("Radmin VPN", "26.64.31.126", 24, 1, 6),
            interface("CloudflareWARP", "172.16.0.2", 24, 5, 6),
            interface("Ethernet", "192.168.0.176", 24, 25, 6),
            interface("vEthernet (WSL)", "172.20.0.1", 20, 2, 6),
            interface("VirtualBox Host-Only", "192.168.56.1", 24, 3, 6),
        ];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 1);
        assert_eq!(
            targets[0].source_ip,
            "192.168.0.176".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(
            targets[0].destination,
            "192.168.0.255".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(
            find_active_ip(&interfaces, None),
            Some("192.168.0.176".parse::<Ipv4Addr>().unwrap())
        );
    }

    #[test]
    fn link_local_and_loopback_interfaces_are_excluded() {
        let interfaces = vec![
            interface("Ethernet", "169.254.10.20", 16, 1, 6),
            interface("Loopback", "127.0.0.1", 8, 1, IF_TYPE_LOOPBACK),
        ];
        assert!(select_beacon_targets(&interfaces, None).is_empty());
        assert_eq!(find_active_ip(&interfaces, None), None);
    }

    #[test]
    fn every_qualifying_lan_interface_gets_a_target() {
        let interfaces = vec![
            interface("Ethernet", "192.168.0.176", 24, 25, 6),
            interface("Wi-Fi", "10.1.2.3", 8, 35, 71),
        ];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 2);
        let destinations: Vec<_> = targets.iter().map(|target| target.destination).collect();
        assert!(destinations.contains(&"192.168.0.255".parse().unwrap()));
        assert!(destinations.contains(&"10.255.255.255".parse().unwrap()));
    }

    #[test]
    fn manual_ip_forces_one_source_and_publication() {
        let interfaces = vec![
            interface("Ethernet", "192.168.0.176", 24, 25, 6),
            interface("Wi-Fi", "10.0.0.5", 24, 20, 71),
        ];
        let manual = Some("192.168.0.176".parse::<Ipv4Addr>().unwrap());
        let targets = select_beacon_targets(&interfaces, manual);
        assert_eq!(targets.len(), 1);
        assert_eq!(
            targets[0].source_ip,
            "192.168.0.176".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(
            targets[0].destination,
            "192.168.0.255".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(find_active_ip(&interfaces, manual), manual);
    }

    #[test]
    fn manual_ip_without_local_adapter_uses_limited_broadcast() {
        let interfaces = vec![interface("Ethernet", "192.168.0.176", 24, 25, 6)];
        let manual = Some("10.9.8.7".parse::<Ipv4Addr>().unwrap());
        let targets = select_beacon_targets(&interfaces, manual);
        assert_eq!(targets.len(), 1);
        assert_eq!(
            targets[0].source_ip,
            "10.9.8.7".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(targets[0].destination, LIMITED_BROADCAST);
        assert!(targets[0].limited_broadcast);
    }

    #[test]
    fn public_corporate_range_is_used_when_no_private_lan_exists() {
        let interfaces = vec![interface("Ethernet", "198.51.100.7", 24, 10, 6)];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 1);
        assert_eq!(
            targets[0].source_ip,
            "198.51.100.7".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(
            targets[0].destination,
            "198.51.100.255".parse::<Ipv4Addr>().unwrap()
        );
    }

    #[test]
    fn private_lan_interface_is_published_before_a_public_one() {
        let interfaces = vec![
            interface("Ethernet", "198.51.100.7", 24, 10, 6),
            interface("Wi-Fi", "192.168.0.176", 24, 25, 71),
        ];
        let targets = select_beacon_targets(&interfaces, None);
        assert_eq!(targets.len(), 2);
        assert_eq!(
            targets[0].source_ip,
            "192.168.0.176".parse::<Ipv4Addr>().unwrap()
        );
        assert_eq!(
            find_active_ip(&interfaces, None),
            Some(targets[0].source_ip)
        );
    }
}
