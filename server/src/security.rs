//! Security headers and rate limits.

use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse as _, Response},
};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Headers of every response. `Cross-Origin-Embedder-Policy` is not among them,
/// because it would block images from other sites.
const HEADERS: [(&str, &str); 7] = [
    ("x-frame-options", "DENY"),
    ("x-content-type-options", "nosniff"),
    // For browsers that are too old for a content security policy.
    ("x-xss-protection", "1; mode=block"),
    ("referrer-policy", "strict-origin-when-cross-origin"),
    ("cross-origin-opener-policy", "same-origin"),
    ("cross-origin-resource-policy", "same-origin"),
    (
        "permissions-policy",
        "accelerometer=(), autoplay=(), camera=(), \
         cross-origin-isolated=(), display-capture=(), encrypted-media=(), \
         fullscreen=(), \
         geolocation=(), gyroscope=(), keyboard-map=(), magnetometer=(), microphone=(), midi=(), \
         payment=(), picture-in-picture=(), publickey-credentials-get=(), \
         screen-wake-lock=(), sync-xhr=(), usb=(), web-share=(), xr-spatial-tracking=()",
    ),
];

/// Headers that would get in the way on a developer's machine.
///
/// The transport policy covers this host only. Whether every other host under
/// the domain can do without plain HTTP is not for this server to say.
///
/// `'unsafe-inline'` is for the scripts that Leptos writes into the page, and
/// for the styles of highlighted code and formulas.
const PRODUCTION_HEADERS: [(&str, &str); 2] = [
    ("strict-transport-security", "max-age=31536000"),
    (
        "content-security-policy",
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline'; \
         style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; font-src 'self' data:; \
         connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'; \
         upgrade-insecure-requests",
    ),
];

/// Also allows what live reload does.
const DEVELOPMENT_HEADERS: [(&str, &str); 1] = [(
    "content-security-policy",
    "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline' 'unsafe-eval'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data: https: http:; \
     font-src 'self' data:; connect-src 'self' ws://localhost:* ws://127.0.0.1:* \
     http://localhost:* http://127.0.0.1:*; frame-ancestors 'none'; base-uri 'self'; \
     form-action 'self'",
)];

/// Adds the security headers to a response.
pub async fn security_headers(
    State(is_production): State<bool>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    let more: &[_] = if is_production {
        &PRODUCTION_HEADERS
    } else {
        &DEVELOPMENT_HEADERS
    };
    for (name, value) in HEADERS.iter().chain(more) {
        response
            .headers_mut()
            .insert(*name, HeaderValue::from_static(value));
    }
    response
}

/// Whether a peer can only be the hosting platform's proxy, or a developer.
/// Visitors come from public addresses. 100.64.0.0/10 is what providers use
/// inside their networks.
fn is_proxy(peer: IpAddr) -> bool {
    match peer {
        IpAddr::V4(ip) => {
            let [first, second, ..] = ip.octets();
            ip.is_loopback() || ip.is_private() || (first == 100 && second & 0xc0 == 64)
        }
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
    }
}

/// The visitor's address.
///
/// Anyone can send the headers that name it, so they count only if they come
/// through a proxy. `do-connecting-ip` is written by DigitalOcean. In
/// `x-forwarded-for`, only the last address is the proxy's own observation, and
/// the ones before it are whatever the visitor sent.
fn client_ip(peer: Option<IpAddr>, headers: &HeaderMap) -> Option<IpAddr> {
    let peer = peer?.to_canonical();
    if !is_proxy(peer) {
        return Some(peer);
    }
    let last = |name: &str| {
        let value = headers.get_all(name).iter().next_back()?.to_str().ok()?;
        let ip: IpAddr = value.rsplit(',').next()?.trim().parse().ok()?;
        Some(ip.to_canonical())
    };
    last("do-connecting-ip")
        .or_else(|| last("x-forwarded-for"))
        .or(Some(peer))
}

/// Allows each visitor a number of requests in a period.
#[derive(Clone)]
struct RateLimiter {
    most: u32,
    period: Duration,
    /// The start of a visitor's current period, and the requests in it.
    visitors: Arc<Mutex<HashMap<IpAddr, (Instant, u32)>>>,
}

impl RateLimiter {
    /// The most visitors to remember.
    const VISITORS: usize = 10_000;

    fn new(most: u32, period: Duration) -> Self {
        Self {
            most,
            period,
            visitors: Arc::default(),
        }
    }

    /// Counts a request.
    ///
    /// # Errors
    ///
    /// Returns the time to wait if it is one too many.
    fn count(&self, ip: Option<IpAddr>, now: Instant) -> Result<(), Duration> {
        let visitor = match ip {
            // A provider gives each customer a whole /64 of these.
            Some(IpAddr::V6(ip)) => Ipv6Addr::from_bits(ip.to_bits() & (u128::MAX << 64)).into(),
            Some(ip) => ip,
            None => Ipv4Addr::UNSPECIFIED.into(),
        };
        let mut visitors = self.visitors.lock().unwrap_or_else(PoisonError::into_inner);
        if visitors.len() >= Self::VISITORS && !visitors.contains_key(&visitor) {
            self.forget_some(&mut visitors, now);
        }
        let (start, requests) = visitors.entry(visitor).or_insert((now, 0));
        let elapsed = now.duration_since(*start);
        if elapsed >= self.period {
            (*start, *requests) = (now, 0);
        }
        if *requests >= self.most {
            return Err(self.period.saturating_sub(elapsed));
        }
        *requests += 1;
        Ok(())
    }

    /// Makes room: first those whose period is over, and if that is nobody, the
    /// tenth that came first. That many at once, so that a flood of addresses
    /// doesn't cause a search for each of them.
    fn forget_some(&self, visitors: &mut HashMap<IpAddr, (Instant, u32)>, now: Instant) {
        visitors.retain(|_, (start, _)| now.duration_since(*start) < self.period);
        if visitors.len() >= Self::VISITORS {
            let mut starts: Vec<Instant> = visitors.values().map(|(start, _)| *start).collect();
            let (_, cut, _) = starts.select_nth_unstable(Self::VISITORS / 10);
            let cut = *cut;
            visitors.retain(|_, (start, _)| *start > cut);
        }
    }
}

/// How much one visitor may ask for.
#[derive(Clone)]
pub struct RateLimits {
    requests: RateLimiter,
    /// Each of these sends a mail.
    messages: RateLimiter,
}

impl Default for RateLimits {
    fn default() -> Self {
        Self {
            requests: RateLimiter::new(100, Duration::from_secs(60)),
            messages: RateLimiter::new(10, Duration::from_secs(600)),
        }
    }
}

/// Where files are served from. They are cheap to send, and one page needs
/// dozens of them, so they don't count.
const FILES: [&str; 3] = ["/pkg/", "/public/", "/fonts/"];

/// Turns away visitors who ask for too much.
pub async fn limit_requests(
    State(limits): State<RateLimits>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if FILES.iter().any(|folder| path.starts_with(folder)) {
        return next.run(request).await;
    }
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>();
    let ip = client_ip(peer.map(|peer| peer.0.ip()), request.headers());
    let now = Instant::now();
    let mut allowed = limits.requests.count(ip, now);
    if allowed.is_ok() && path == "/api/contact" {
        allowed = limits.messages.count(ip, now);
    }
    match allowed {
        Ok(()) => next.run(request).await,
        Err(wait) => {
            tracing::warn!(path, ?ip, "Too many requests");
            let seconds = wait.as_secs() + 1;
            (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, seconds.to_string())],
                format!("Too many requests. Try again in {seconds} seconds."),
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> Option<IpAddr> {
        Some(text.parse().unwrap())
    }

    #[test]
    fn requests_are_counted_per_visitor_and_period() {
        let limiter = RateLimiter::new(2, Duration::from_secs(60));
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let (ada, bob) = (ip("192.0.2.1"), ip("192.0.2.2"));
        assert_eq!(limiter.count(ada, start), Ok(()));
        assert_eq!(limiter.count(ada, after(20)), Ok(()));
        assert_eq!(limiter.count(ada, after(20)), Err(Duration::from_secs(40)));
        assert_eq!(limiter.count(bob, after(20)), Ok(()));
        assert_eq!(limiter.count(ada, after(60)), Ok(()));
    }

    #[test]
    fn one_ipv6_customer_is_one_visitor() {
        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        let now = Instant::now();
        assert!(limiter.count(ip("2001:db8:1:2::1"), now).is_ok());
        assert!(limiter.count(ip("2001:db8:1:2:ffff::9"), now).is_err());
        assert!(limiter.count(ip("2001:db8:1:3::1"), now).is_ok());
    }

    #[test]
    fn memory_is_bounded_and_the_latest_visitors_are_kept() {
        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        let start = Instant::now();
        let visitor = |i: usize| Some(IpAddr::V4(Ipv4Addr::from_bits(i as u32 + 1)));
        let at = |i: usize| start + Duration::from_micros(i as u64);
        let total = RateLimiter::VISITORS + 1;
        for i in 0..total {
            assert!(limiter.count(visitor(i), at(i)).is_ok());
        }
        let count = || limiter.visitors.lock().unwrap().len();
        assert!(count() <= RateLimiter::VISITORS, "{}", count());
        assert!(count() > RateLimiter::VISITORS / 2, "{}", count());
        // Still limited.
        assert!(limiter.count(visitor(total - 1), at(total)).is_err());

        // Once their period is over, all of them make room.
        for i in total..2 * total {
            let _ = limiter.count(visitor(i), at(i) + Duration::from_secs(60));
        }
        assert!(count() <= RateLimiter::VISITORS, "{}", count());
    }

    #[test]
    fn visitors_cannot_choose_their_address() {
        let found = |peer: &str, headers: &[(&'static str, &'static str)]| {
            let mut map = HeaderMap::new();
            for (name, value) in headers {
                map.append(*name, HeaderValue::from_static(value));
            }
            client_ip(ip(peer), &map).unwrap().to_string()
        };
        let forwarded = [("x-forwarded-for", "192.0.2.66, 203.0.113.7")];
        for proxy in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "100.64.0.1", "::1"] {
            assert_eq!(found(proxy, &forwarded), "203.0.113.7", "{proxy}");
        }
        for visitor in ["198.51.100.1", "100.128.0.1", "2001:db8::1"] {
            assert_eq!(found(visitor, &forwarded), visitor);
        }
        assert_eq!(found("::ffff:10.0.0.1", &forwarded), "203.0.113.7");
        let twice = [
            ("x-forwarded-for", "192.0.2.66"),
            ("x-forwarded-for", "203.0.113.7"),
        ];
        assert_eq!(found("10.0.0.1", &twice), "203.0.113.7");
        let platform = [
            ("x-forwarded-for", "203.0.113.7, 198.51.100.9"),
            ("do-connecting-ip", "203.0.113.7"),
        ];
        assert_eq!(found("10.0.0.1", &platform), "203.0.113.7");
        assert_eq!(found("10.0.0.1", &[("x-forwarded-for", "no")]), "10.0.0.1");
        assert_eq!(client_ip(None, &HeaderMap::new()), None);
    }
}
