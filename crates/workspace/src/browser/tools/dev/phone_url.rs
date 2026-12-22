//! The address a phone on the same network can open: `localhost` and other loopback hosts become this PC's
//! network address, so a local dev server opens on the phone from the QR code.

use std::net::{IpAddr, UdpSocket};

const LOOPBACK_HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"];

/// This PC's address on the local network. A UDP "connect" picks the outgoing interface without sending anything.
pub(super) fn network_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    let address = socket.local_addr().ok()?.ip();
    (!address.is_loopback() && !address.is_unspecified()).then_some(address)
}

/// Where the host sits in the address: (start, end) byte offsets, without user info or port.
fn host_span(url: &str) -> Option<(usize, usize)> {
    let authority_start = url.find("://")? + 3;
    let rest = &url[authority_start..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let host_start = authority.rfind('@').map_or(0, |at| at + 1);
    let host = &authority[host_start..];
    let host_len = if host.starts_with('[') { host.find(']').map_or(host.len(), |end| end + 1) } else { host.find(':').unwrap_or(host.len()) };
    Some((authority_start + host_start, authority_start + host_start + host_len))
}

/// `url` with a loopback host swapped for `address`; None when the host is not loopback.
pub(super) fn with_network_host(url: &str, address: IpAddr) -> Option<String> {
    let (start, end) = host_span(url)?;
    let host = url[start..end].to_ascii_lowercase();
    if !LOOPBACK_HOSTS.contains(&host.as_str()) {
        return None;
    }
    let replacement = match address {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    };
    Some(format!("{}{}{}", &url[..start], replacement, &url[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    const LAN: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));

    #[::core::prelude::v1::test]
    fn localhost_becomes_the_network_address_and_keeps_port_and_path() {
        assert_eq!(with_network_host("http://localhost:8000/admin?x=1", LAN).as_deref(), Some("http://192.168.1.20:8000/admin?x=1"));
        assert_eq!(with_network_host("http://127.0.0.1/", LAN).as_deref(), Some("http://192.168.1.20/"));
        assert_eq!(with_network_host("http://[::1]:3000", LAN).as_deref(), Some("http://192.168.1.20:3000"));
        assert_eq!(with_network_host("http://LOCALHOST", LAN).as_deref(), Some("http://192.168.1.20"));
    }

    #[::core::prelude::v1::test]
    fn other_hosts_are_left_alone() {
        assert_eq!(with_network_host("https://example.com/localhost", LAN), None);
        assert_eq!(with_network_host("http://myapp.test/", LAN), None);
        assert_eq!(with_network_host("file:///C:/site/index.html", LAN), None);
    }
}
