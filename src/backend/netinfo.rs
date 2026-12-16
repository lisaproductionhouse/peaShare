//! Lấy địa chỉ IP LAN thật của máy để hiển thị cho thiết bị khác kết nối tới.

use std::net::{IpAddr, Ipv4Addr};

/// Địa chỉ IPv4 của máy trong mạng LAN, hoặc `None` nếu máy chưa có mạng.
///
/// Ưu tiên địa chỉ của card mạng đang dùng để ra ngoài (đúng cái người dùng cần trong hầu hết
/// các trường hợp, kể cả khi máy có nhiều card như VPN/máy ảo); nếu không xác định được thì lấy
/// card đầu tiên có IP riêng (192.168.x.x, 10.x.x.x, 172.16–31.x.x).
pub fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    if let Ok(IpAddr::V4(ip)) = local_ip_address::local_ip() {
        if is_usable(&ip) {
            return Some(ip);
        }
    }
    local_ip_address::list_afinet_netifas()
        .ok()?
        .into_iter()
        .find_map(|(_name, ip)| match ip {
            IpAddr::V4(v4) if is_private_lan(&v4) => Some(v4),
            _ => None,
        })
}

/// Địa chỉ có thể đưa cho thiết bị khác để kết nối tới (loại loopback, link-local, v.v.).
fn is_usable(ip: &Ipv4Addr) -> bool {
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast())
}

fn is_private_lan(ip: &Ipv4Addr) -> bool {
    ip.is_private() && !ip.is_loopback()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usable_addresses_exclude_loopback_and_link_local() {
        assert!(is_usable(&Ipv4Addr::new(192, 168, 2, 195)));
        assert!(is_usable(&Ipv4Addr::new(10, 0, 0, 7)));
        assert!(
            is_usable(&Ipv4Addr::new(8, 8, 8, 8)),
            "máy nối thẳng Internet vẫn dùng được"
        );
        assert!(!is_usable(&Ipv4Addr::LOCALHOST));
        assert!(!is_usable(&Ipv4Addr::UNSPECIFIED));
        assert!(!is_usable(&Ipv4Addr::new(169, 254, 3, 4)));
        assert!(!is_usable(&Ipv4Addr::new(224, 0, 0, 1)));
        assert!(!is_usable(&Ipv4Addr::BROADCAST));
    }

    #[test]
    fn private_lan_ranges() {
        assert!(is_private_lan(&Ipv4Addr::new(192, 168, 1, 10)));
        assert!(is_private_lan(&Ipv4Addr::new(172, 16, 5, 1)));
        assert!(is_private_lan(&Ipv4Addr::new(10, 1, 2, 3)));
        assert!(!is_private_lan(&Ipv4Addr::new(8, 8, 4, 4)));
        assert!(!is_private_lan(&Ipv4Addr::LOCALHOST));
    }
}
