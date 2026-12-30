//! Finding other devices on the same network, whatever kind of network that is.
//!
//! Everyone calls out to all, and answers those who do. A phone that is the hotspot, or a cable
//! that acts as a network card, does not always pass such calls on, so the addresses of gateways
//! and of devices met before are asked directly as well. On Wi-Fi a phone also asks its neighbours
//! one by one. That helps where a hotspot loses what is meant for everybody: whoever calls makes
//! itself known, and from then on both can reach each other.

use crate::model::Kind;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// The version, and the sign that it is one of ours.
    pub zr: u8,
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub os: String,
    pub port: u16,
    /// Please answer.
    pub ask: bool,
    /// "I cannot reach this one, may it call me?" That gets past a firewall that lets calls out
    /// but not in, as the one of Windows does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub want: Option<String>,
    #[serde(default)]
    pub laptop: bool,
}

/// What kind of road an address is on, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Road {
    /// This very computer, so the cable with ADB.
    Adb,
    Usb,
    Cable,
    Wifi,
    Vpn,
    /// No network at all, see `blue.rs`.
    Bluetooth,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Net {
    pub name: String,
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub road: Road,
}

impl Net {
    fn has(&self, ip: Ipv4Addr) -> bool {
        let m = self.mask.to_bits();
        ip.to_bits() & m == self.ip.to_bits() & m
    }

    fn all(&self) -> Ipv4Addr {
        Ipv4Addr::from_bits(self.ip.to_bits() | !self.mask.to_bits())
    }
}

/// The networks this device is on now.
pub fn nets() -> Vec<Net> {
    let mut v: Vec<Net> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match &i.addr {
            if_addrs::IfAddr::V4(a) if !a.ip.is_loopback() && !a.ip.is_unspecified() => {
                Some(Net { road: road_of(&i.name, a.ip, a.netmask), name: i.name, ip: a.ip, mask: a.netmask })
            }
            _ => None,
        })
        // Mobile data has no neighbours.
        .filter(|n| !["rmnet", "ccmni", "v4-rmnet", "pdp"].iter().any(|p| n.name.starts_with(p)))
        .collect();
    v.sort_by_key(|n| (n.road, n.ip.is_link_local()));
    v
}

fn road_of(name: &str, ip: Ipv4Addr, mask: Ipv4Addr) -> Road {
    let n = name.to_lowercase();
    let has = |all: &[&str]| all.iter().any(|p| n.contains(p));
    if has(&["rndis", "usb", "ncm"]) {
        Road::Usb
    } else if has(&["tun", "tap", "wg", "tailscale", "zerotier", "vpn", "ppp"]) || mask.to_bits() == u32::MAX
    {
        Road::Vpn
    } else if has(&["wlan", "wl", "wi-fi", "wifi", "ap", "swlan", "wireless"]) {
        Road::Wifi
    } else if ip.octets()[..2] == [192, 168] && [42, 137].contains(&ip.octets()[2]) && mask.octets()[3] == 0 {
        // Where Android puts its USB network, and Windows its hotspot. Names say little there.
        if ip.octets()[2] == 42 { Road::Usb } else { Road::Wifi }
    } else {
        Road::Cable
    }
}

/// The road to an address.
pub fn road_to(ip: IpAddr, nets: &[Net]) -> Road {
    match ip {
        IpAddr::V4(ip) if ip.is_loopback() => Road::Adb,
        IpAddr::V4(ip) => nets.iter().find(|n| n.has(ip)).map_or(Road::Vpn, |n| n.road),
        IpAddr::V6(_) => Road::Vpn,
    }
}

/// Where to call: everybody on each network, and some directly.
pub fn targets(nets: &[Net], direct: impl IntoIterator<Item = Ipv4Addr>, port: u16) -> Vec<SocketAddr> {
    let mut v = vec![Ipv4Addr::BROADCAST];
    for n in nets {
        // A network of one or two has no address for all.
        if n.mask.to_bits() < u32::MAX - 1 {
            v.push(n.all());
        }
    }
    v.extend(direct.into_iter().filter(|d| !nets.iter().any(|n| n.ip == *d)));
    v.sort_unstable();
    v.dedup();
    v.into_iter().map(|ip| (ip, port).into()).collect()
}

/// The next few neighbours on Wi-Fi to ask one by one. All of them in four seconds, then a rest.
pub fn doors(nets: &[Net], round: u32, port: u16) -> Vec<SocketAddr> {
    const AT_ONCE: u32 = 32;
    let first = round % 32 * AT_ONCE;
    let mut v = vec![];
    for n in nets.iter().filter(|n| n.road == Road::Wifi) {
        // In a large network the ones nearby, which is where a router puts who comes at the same time.
        let mask = n.mask.to_bits() | 0xFFFF_FF00;
        let (start, size) = (n.ip.to_bits() & mask, !mask);
        // Not the first and the last, which are no devices.
        let some = (first..first + AT_ONCE).filter(|i| (1..size).contains(i));
        v.extend(some.map(|i| Ipv4Addr::from_bits(start + i)).filter(|ip| *ip != n.ip));
    }
    v.into_iter().map(|ip| (ip, port).into()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_neighbour_on_wifi_is_asked_once_and_nobody_else() {
        let net = |road, ip: [u8; 4], mask: [u8; 4]| Net {
            name: String::new(),
            ip: ip.into(),
            mask: mask.into(),
            road,
        };
        let all = |nets: &[Net]| -> Vec<String> {
            (0..32).flat_map(|r| doors(nets, r, 9)).map(|a| a.ip().to_string()).collect()
        };
        let home = all(&[net(Road::Wifi, [192, 168, 43, 7], [255, 255, 255, 0])]);
        assert_eq!((home.len(), &*home[0], &*home[252]), (253, "192.168.43.1", "192.168.43.254"));
        assert!(!home.contains(&"192.168.43.7".into()));
        // An iPhone's hotspot is a small one, a company's network a large one.
        let phone = all(&[net(Road::Wifi, [172, 20, 10, 3], [255, 255, 255, 240])]);
        assert_eq!((phone.len(), &*phone[12]), (13, "172.20.10.14"));
        let large = all(&[net(Road::Wifi, [10, 4, 9, 200], [255, 255, 0, 0])]);
        assert_eq!((large.len(), &*large[0]), (253, "10.4.9.1"));
        assert!(all(&[net(Road::Cable, [10, 0, 0, 5], [255, 255, 255, 0])]).is_empty());
    }

    #[test]
    fn roads_are_told_apart() {
        let net = |name: &str, ip: [u8; 4]| {
            let (ip, mask) = (Ipv4Addr::from(ip), Ipv4Addr::new(255, 255, 255, 0));
            Net { road: road_of(name, ip, mask), name: name.into(), ip, mask }
        };
        let all = [
            net("wlan0", [192, 168, 1, 5]),
            net("rndis0", [10, 90, 3, 1]),
            net("Ethernet 4", [192, 168, 42, 17]),
            net("Ethernet", [10, 0, 0, 9]),
        ];
        let roads: Vec<_> = all.iter().map(|n| n.road).collect();
        assert_eq!(roads, [Road::Wifi, Road::Usb, Road::Usb, Road::Cable]);
        assert_eq!(road_to([10, 90, 3, 77].into(), &all), Road::Usb);
        assert_eq!(road_to([127, 0, 0, 1].into(), &all), Road::Adb);
        let t = targets(&all, [Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(192, 168, 1, 5)], 9);
        let t: Vec<_> = t.iter().map(|a| a.ip().to_string()).collect();
        assert_eq!(
            t,
            [
                "10.0.0.255",
                "10.90.3.255",
                "192.168.1.1",
                "192.168.1.255",
                "192.168.42.255",
                "255.255.255.255"
            ]
        );
    }
}
