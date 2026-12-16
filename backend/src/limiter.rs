use axum::{
    Json,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Shared limit across all model-backed study routes.
pub const AI_PER_MINUTE: u32 = 30;
/// Separate quota for audio so playback does not consume the study quota.
pub const TTS_PER_MINUTE: u32 = 120;
const WINDOW: Duration = Duration::from_secs(60);
const MAX_TRACKED_CLIENTS: usize = 32768;
const MAX_FORWARDED_HOPS: usize = 16;

pub struct Network {
    address: IpAddr,
    prefix: u32,
}

impl Network {
    /// Only explicit IPs and CIDRs qualify as trusted proxies.
    pub fn parse(value: &str) -> Result<Self, String> {
        let (raw, prefix) = value
            .split_once('/')
            .map_or((value, None), |(a, b)| (a, Some(b)));
        let error = || String::from("TRUST_PROXY must contain explicit IP addresses or CIDRs");
        let mut address = raw.parse::<IpAddr>().map_err(|_| error())?;
        let width = if address.is_ipv4() { 32 } else { 128 };
        let mut prefix = match prefix {
            Some(p) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => p
                .parse::<u32>()
                .ok()
                .filter(|n| *n <= width)
                .ok_or_else(error)?,
            Some(_) => return Err(error()),
            None => width,
        };
        if address.is_ipv6() && address.to_canonical().is_ipv4() && prefix >= 96 {
            address = address.to_canonical();
            prefix -= 96;
        }
        Ok(Self { address, prefix })
    }

    fn contains(&self, other: IpAddr) -> bool {
        match (self.address, other.to_canonical()) {
            (IpAddr::V4(a), IpAddr::V4(b)) => {
                self.prefix == 0 || ((u32::from(a) ^ u32::from(b)) >> (32 - self.prefix)) == 0
            }
            (IpAddr::V6(a), IpAddr::V6(b)) => {
                self.prefix == 0 || ((u128::from(a) ^ u128::from(b)) >> (128 - self.prefix)) == 0
            }
            _ => false,
        }
    }
}

fn is_trusted(ip: IpAddr, trusted: &[Network]) -> bool {
    let canonical = ip.to_canonical();
    trusted.iter().any(|network| network.contains(canonical))
}

/// Walk right-to-left from the socket peer across trusted hops only; never let untrusted
/// left-hand garbage collapse the client identity back to the reverse proxy's own IP.
fn client_ip(peer: IpAddr, headers: &HeaderMap, trusted: &[Network]) -> IpAddr {
    let peer = peer.to_canonical();
    if !is_trusted(peer, trusted) {
        return peer;
    }
    let values: Vec<_> = headers.get_all("x-forwarded-for").iter().collect();
    let mut client = peer;
    let mut hops_seen = 0_usize;
    'headers: for value in values.into_iter().rev() {
        let Ok(raw_header) = value.to_str() else {
            break;
        };
        for part in raw_header.rsplit(',') {
            if !is_trusted(client, trusted) {
                break 'headers;
            }
            let candidate = part.trim();
            if candidate.is_empty() {
                continue;
            }
            if hops_seen == MAX_FORWARDED_HOPS {
                break 'headers;
            }
            match candidate.parse::<IpAddr>() {
                Ok(hop) => {
                    client = hop.to_canonical();
                    hops_seen += 1;
                }
                Err(_) => break 'headers,
            }
        }
    }
    client
}

fn split_host_port(raw: &str) -> Option<(String, Option<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 255 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with('[') {
        let end = lower.find(']')?;
        let host = lower[..=end].to_owned();
        let rest = &lower[end + 1..];
        if rest.is_empty() {
            Some((host, None))
        } else {
            let port = rest.strip_prefix(':')?;
            (!port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
                .then(|| (host, Some(port.to_owned())))
        }
    } else if let Some((host, port)) = lower.rsplit_once(':') {
        if host.is_empty()
            || port.is_empty()
            || host.contains(':')
            || !port.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some((host.to_owned(), Some(port.to_owned())))
    } else {
        Some((lower, None))
    }
}

/// Enforce Fetch Metadata (`Sec-Fetch-Site`) and `Origin` matching on state-changing/paid API routes.
fn is_same_origin_request(
    peer: IpAddr,
    headers: &HeaderMap,
    uri_authority: Option<&str>,
    trusted: &[Network],
) -> bool {
    if let Some(sec_site) = headers.get("sec-fetch-site") {
        let Ok(value) = sec_site.to_str() else {
            return false;
        };
        let trimmed = value.trim();
        if !trimmed.eq_ignore_ascii_case("same-origin") && !trimmed.eq_ignore_ascii_case("none") {
            return false;
        }
    }

    if let Some(origin_header) = headers.get(header::ORIGIN) {
        let Ok(origin_raw) = origin_header.to_str() else {
            return false;
        };
        let trimmed = origin_raw.trim();
        let (orig_scheme, orig_default_port, orig_authority) =
            if let Some(rest) = trimmed.strip_prefix("https://") {
                ("https", "443", rest)
            } else if let Some(rest) = trimmed.strip_prefix("http://") {
                ("http", "80", rest)
            } else {
                return false;
            };
        if orig_authority.contains(['/', '?', '#', '@']) {
            return false;
        }
        let Some((orig_host, orig_port)) = split_host_port(orig_authority) else {
            return false;
        };

        let peer_trusted = is_trusted(peer, trusted);
        let forwarded_host = if peer_trusted {
            headers
                .get("x-forwarded-host")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.split(',').next())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        let target_raw = forwarded_host
            .or_else(|| {
                headers
                    .get(header::HOST)
                    .and_then(|v| v.to_str().ok())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .or(uri_authority);
        let Some(target_raw) = target_raw else {
            return false;
        };
        let Some((target_host, target_port)) = split_host_port(target_raw) else {
            return false;
        };

        let trusted_https = peer_trusted
            && headers
                .get("x-forwarded-proto")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.split(',').next())
                .is_some_and(|proto| proto.trim().eq_ignore_ascii_case("https"));
        if trusted_https && orig_scheme != "https" {
            return false;
        }
        let target_default_port = if trusted_https {
            "443"
        } else {
            orig_default_port
        };

        if orig_host != target_host
            || orig_port.as_deref().unwrap_or(orig_default_port)
                != target_port.as_deref().unwrap_or(target_default_port)
        {
            return false;
        }
    }

    true
}

struct ClientWindow {
    count: u32,
    reset: Instant,
}

struct Windows {
    active: HashMap<IpAddr, ClientWindow>,
    next_cleanup: Instant,
}

pub struct Limiter {
    quota: u32,
    trusted: Arc<[Network]>,
    windows: Mutex<Windows>,
}

impl Limiter {
    /// Creates one local quota shared by the routes to which it is mounted.
    pub fn new(quota: u32, trusted: Arc<[Network]>) -> Self {
        // minimal-debt: quotas are per process; when multiple replicas share one quota,
        // move enforcement to the host's shared rate limiter.
        Self {
            quota,
            trusted,
            windows: Mutex::new(Windows {
                active: HashMap::new(),
                next_cleanup: Instant::now() + WINDOW,
            }),
        }
    }

    fn charge(&self, address: IpAddr, now: Instant) -> (bool, u32, u64) {
        // Aggregate native IPv6 by /56 residential prefix so rotating interface IDs share one quota.
        let address = match address.to_canonical() {
            IpAddr::V4(v4) => IpAddr::V4(v4),
            IpAddr::V6(v6) => IpAddr::V6(Ipv6Addr::from((u128::from(v6) >> 72) << 72)),
        };
        let mut windows = self.windows.lock().unwrap_or_else(|e| e.into_inner());
        if now >= windows.next_cleanup {
            windows.active.retain(|_, window| window.reset > now);
            windows.next_cleanup = now + WINDOW;
        }
        if windows.active.len() >= MAX_TRACKED_CLIENTS && !windows.active.contains_key(&address) {
            return (false, 0, WINDOW.as_secs());
        }
        let window = windows.active.entry(address).or_insert(ClientWindow {
            count: 0,
            reset: now + WINDOW,
        });
        if now >= window.reset {
            *window = ClientWindow {
                count: 0,
                reset: now + WINDOW,
            };
        }
        let allowed = window.count < self.quota;
        if allowed {
            window.count += 1;
        }
        let reset = window.reset.saturating_duration_since(now);
        let reset_seconds = reset.as_secs() + u64::from(reset.subsec_nanos() > 0);
        (allowed, self.quota - window.count, reset_seconds)
    }
}

/// Reject cross-origin requests first, then apply client quotas before calling an upstream model.
pub async fn enforce(
    State(limiter): State<Arc<Limiter>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if !is_same_origin_request(
        peer.ip(),
        request.headers(),
        request.uri().authority().map(|a| a.as_str()),
        &limiter.trusted,
    ) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "CROSS_ORIGIN_FORBIDDEN" })),
        )
            .into_response();
    }
    let address = client_ip(peer.ip(), request.headers(), &limiter.trusted);
    let (allowed, remaining, reset) = limiter.charge(address, Instant::now());
    let mut response = if allowed {
        next.run(request).await
    } else {
        let mut response = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": "TOO_MANY_REQUESTS", "message": "请求过于频繁，请稍后再试。"
            })),
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from(reset));
        response
    };
    let headers = response.headers_mut();
    headers.insert("ratelimit-limit", HeaderValue::from(limiter.quota));
    headers.insert("ratelimit-remaining", HeaderValue::from(remaining));
    headers.insert("ratelimit-reset", HeaderValue::from(reset));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trusts_the_contiguous_proxy_chain_and_ignores_spoofed_prefix_garbage() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("198.51.100.1, 203.0.113.7"),
        );
        assert_eq!(client_ip(peer, &headers, &[]), peer);
        let trusted = [Network::parse("127.0.0.1/32").unwrap()];
        assert_eq!(
            client_ip(peer, &headers, &trusted).to_string(),
            "203.0.113.7"
        );

        let mut spoofed = HeaderMap::new();
        spoofed.insert(
            "x-forwarded-for",
            HeaderValue::from_static("not-an-ip-spoofed-by-client, 198.51.100.9, 203.0.113.7"),
        );
        assert_eq!(
            client_ip(peer, &spoofed, &trusted).to_string(),
            "203.0.113.7"
        );

        for invalid in [
            "",
            "1",
            "127.0.0.1/33",
            "::1/129",
            "127.0.0.1/+24",
            "loopback",
        ] {
            assert!(Network::parse(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn blocks_cross_origin_requests_while_allowing_same_origin_and_trusted_proxies() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        let trusted = [Network::parse("127.0.0.1/32").unwrap()];

        let mut cli = HeaderMap::new();
        cli.insert(header::HOST, HeaderValue::from_static("127.0.0.1:59100"));
        assert!(is_same_origin_request(peer, &cli, None, &[]));

        let mut browser = cli.clone();
        browser.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:59100"),
        );
        browser.insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        assert!(is_same_origin_request(peer, &browser, None, &[]));

        let mut wrong_port = cli.clone();
        wrong_port.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://127.0.0.1:3000"),
        );
        assert!(!is_same_origin_request(peer, &wrong_port, None, &[]));

        let mut cross_site = cli.clone();
        cross_site.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        assert!(!is_same_origin_request(peer, &cross_site, None, &[]));

        let mut null_origin = cli.clone();
        null_origin.insert(header::ORIGIN, HeaderValue::from_static("null"));
        assert!(!is_same_origin_request(peer, &null_origin, None, &[]));

        let mut https_proxy = HeaderMap::new();
        https_proxy.insert(header::HOST, HeaderValue::from_static("127.0.0.1:59100"));
        https_proxy.insert(
            "x-forwarded-host",
            HeaderValue::from_static("lingo.example.com"),
        );
        https_proxy.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        https_proxy.insert(
            header::ORIGIN,
            HeaderValue::from_static("https://lingo.example.com"),
        );
        assert!(is_same_origin_request(peer, &https_proxy, None, &trusted));

        https_proxy.insert(
            header::ORIGIN,
            HeaderValue::from_static("http://lingo.example.com"),
        );
        assert!(!is_same_origin_request(peer, &https_proxy, None, &trusted));
    }

    #[test]
    fn aggregates_ipv6_resets_and_separates_quotas() {
        let limiter = Limiter::new(1, Arc::from([]));
        let speech = Limiter::new(1, Arc::from([]));
        let first = "2001:db8:0:ab01::1".parse().unwrap();
        let second = "2001:db8:0:abf0::2".parse().unwrap();
        let now = Instant::now();
        assert_eq!(limiter.charge(first, now), (true, 0, 60));
        assert_eq!(limiter.charge(second, now), (false, 0, 60));
        assert_eq!(speech.charge(second, now), (true, 0, 60));
        assert_eq!(limiter.charge(first, now + WINDOW), (true, 0, 60));
    }
}
