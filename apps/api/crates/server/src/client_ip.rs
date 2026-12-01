//! Resolving the client's IP address.
//!
//! By default we use the TCP peer address from `ConnectInfo`. Only when
//! `TRUST_PROXY=true` do we look at `X-Forwarded-For`, and then only at its
//! *nearest* hop (the right-most entry, appended by our own reverse proxy):
//! everything to its left was supplied by the client and is trivially spoofable.

use std::net::{IpAddr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::http::{Extensions, HeaderMap};

const X_FORWARDED_FOR: &str = "x-forwarded-for";

/// Best-effort client address; `None` only if the server was started without
/// connect info (e.g. a misconfigured test harness).
pub fn resolve(headers: &HeaderMap, extensions: &Extensions, trust_proxy: bool) -> Option<IpAddr> {
    let peer = extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    resolve_from(headers, peer, trust_proxy)
}

pub fn resolve_from(
    headers: &HeaderMap,
    peer: Option<IpAddr>,
    trust_proxy: bool,
) -> Option<IpAddr> {
    let forwarded = trust_proxy
        .then(|| nearest_forwarded_hop(headers))
        .flatten();
    forwarded.or(peer).map(|ip| ip.to_canonical())
}

fn nearest_forwarded_hop(headers: &HeaderMap) -> Option<IpAddr> {
    let last = headers
        .get_all(X_FORWARDED_FOR)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .rfind(|hop| !hop.is_empty())?;
    last.parse::<IpAddr>()
        .ok()
        .or_else(|| last.parse::<SocketAddr>().ok().map(|addr| addr.ip()))
}

/// Key used to bucket a client for rate limiting. IPv6 clients are grouped by
/// their /64 prefix, since a single subscriber usually controls a whole /64.
pub fn rate_limit_subject(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let prefix = u128::from(v6) & !u128::from(u64::MAX);
            format!("{}/64", std::net::Ipv6Addr::from(prefix))
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(xff: &[&str]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for value in xff {
            map.append(X_FORWARDED_FOR, HeaderValue::from_str(value).unwrap());
        }
        map
    }

    const PEER: &str = "10.0.0.1";

    fn peer() -> Option<IpAddr> {
        PEER.parse().ok()
    }

    #[test]
    fn ignores_forwarded_for_unless_trusted() {
        let h = headers(&["203.0.113.7"]);
        assert_eq!(resolve_from(&h, peer(), false), peer());
    }

    #[test]
    fn uses_nearest_hop_when_trusted() {
        let h = headers(&["1.1.1.1, 2.2.2.2", "203.0.113.7"]);
        assert_eq!(
            resolve_from(&h, peer(), true),
            Some("203.0.113.7".parse().unwrap())
        );
        let h = headers(&["198.51.100.1, 203.0.113.9 "]);
        assert_eq!(
            resolve_from(&h, peer(), true),
            Some("203.0.113.9".parse().unwrap())
        );
    }

    #[test]
    fn falls_back_to_peer_on_garbage() {
        let h = headers(&["unknown"]);
        assert_eq!(resolve_from(&h, peer(), true), peer());
        assert_eq!(resolve_from(&HeaderMap::new(), peer(), true), peer());
    }

    #[test]
    fn accepts_hops_with_ports_and_maps_ipv4_in_ipv6() {
        let h = headers(&["[2001:db8::1]:443"]);
        assert_eq!(
            resolve_from(&h, peer(), true),
            Some("2001:db8::1".parse().unwrap())
        );
        let mapped: IpAddr = "::ffff:192.0.2.1".parse().unwrap();
        assert_eq!(
            resolve_from(&HeaderMap::new(), Some(mapped), false),
            Some("192.0.2.1".parse().unwrap())
        );
    }

    #[test]
    fn groups_ipv6_by_prefix() {
        assert_eq!(
            rate_limit_subject("2001:db8:1:2:3:4:5:6".parse().unwrap()),
            "2001:db8:1:2::/64"
        );
        assert_eq!(
            rate_limit_subject("192.0.2.1".parse().unwrap()),
            "192.0.2.1"
        );
    }
}
