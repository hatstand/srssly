//! Keeps the feed proxy to the public internet: only http(s) URLs, and only
//! addresses that aren't loopback, private, link-local or otherwise
//! reserved. Names are checked after resolving, and the client connects to
//! exactly the addresses checked, so DNS rebinding can't slip past.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

/// A URL the proxy may fetch: http or https, no user info, and a host that
/// is a name or a public address.
pub fn check_url(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() {
        return None;
    }
    if url.password().is_some() {
        return None;
    }
    match url.host()? {
        url::Host::Domain(name) => (!is_local_name(name)).then_some(url),
        url::Host::Ipv4(ip) => is_public(IpAddr::V4(ip)).then_some(url),
        url::Host::Ipv6(ip) => is_public(IpAddr::V6(ip)).then_some(url),
    }
}

/// Names that only mean something on the local network.
fn is_local_name(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    !name.contains('.')
        || ["localhost", "local", "internal", "lan", "home.arpa"]
            .iter()
            .any(|suffix| name == *suffix || name.ends_with(&format!(".{suffix}")))
}

/// Whether an address is on the public internet.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => {
            if let Some(v4) = embedded_v4(v6) {
                return is_public_v4(v4);
            }
            let s = v6.segments();
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || s[0] & 0xfe00 == 0xfc00 // unique local
                || s[0] & 0xffc0 == 0xfe80 // link-local
                || s[0] & 0xffc0 == 0xfec0 // site-local (deprecated)
                || (s[0], s[1]) == (0x2001, 0x0db8) // documentation
                || s[0] == 0x0100) // discard-only
        }
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(a == 0
        || a == 10
        || a == 127
        || a >= 224 // multicast, reserved, broadcast
        || (a == 100 && (64..128).contains(&b)) // carrier-grade NAT
        || (a == 169 && b == 254)
        || (a == 172 && (16..32).contains(&b))
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && (c == 0 || c == 2)) // IETF, documentation
        || (a == 198 && (b == 18 || b == 19)) // benchmarking
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

/// The IPv4 address inside a mapped, compatible, NAT64 or 6to4 address.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    let tail = Ipv4Addr::new((s[6] >> 8) as u8, s[6] as u8, (s[7] >> 8) as u8, s[7] as u8);
    match s {
        [0, 0, 0, 0, 0, 0xffff, ..] | [0, 0, 0, 0, 0, 0, ..] => Some(tail),
        [0x64, 0xff9b, 0, 0, 0, 0, ..] => Some(tail),
        [0x2002, hi, lo, ..] => Some(Ipv4Addr::new(
            (hi >> 8) as u8,
            hi as u8,
            (lo >> 8) as u8,
            lo as u8,
        )),
        _ => None,
    }
}

/// Resolves with the system resolver and keeps only public addresses, so the
/// connection can only go to an address [`is_public`] passed.
pub struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let public: Vec<SocketAddr> = found.filter(|a| is_public(a.ip())).collect();
            if public.is_empty() {
                return Err(format!("{} has no public address", name.as_str()).into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        for ok in [
            "https://xkcd.com/rss.xml",
            "http://www.smbc-comics.com/comic/rss",
            "https://93.184.215.14:8443/feed",
            "https://[2606:4700::1111]/",
        ] {
            assert!(check_url(ok).is_some(), "{ok}");
        }
        for bad in [
            "file:///etc/passwd",
            "ftp://example.com/",
            "https://user@example.com/",
            "https://:pw@example.com/",
            "http://localhost/",
            "http://LOCALHOST./",
            "http://printer.local/",
            "http://marvin/",
            "http://relay.internal/",
            "http://127.0.0.1/",
            "http://2130706433/", // 127.0.0.1 as one number
            "http://0x7f.1/",
            "http://10.0.0.1/",
            "http://169.254.169.254/latest/meta-data",
            "http://100.65.55.75:5173/", // Tailscale
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[fd7a:115c:a1e0::1]/", // Tailscale IPv6
            "http://[fe80::1]/",
            "not a url",
        ] {
            assert!(check_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn embedded_addresses_are_checked() {
        let private = [
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:c0a8:101::1",
            "::127.0.0.1",
        ];
        for ip in private {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(is_public("64:ff9b::808:808".parse().unwrap()));
        assert!(is_public("2a00:1450:4009:81f::200e".parse().unwrap()));
        assert!(is_public("8.8.8.8".parse().unwrap()));
    }

    #[tokio::test]
    async fn resolver_drops_private_addresses() {
        let resolve = |host: &str| PublicResolver.resolve(host.parse().unwrap());
        assert!(resolve("localhost").await.is_err());
    }
}
