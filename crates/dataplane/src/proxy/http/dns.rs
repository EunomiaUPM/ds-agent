/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

//! Anti-SSRF DNS resolver with 30 s L1 IP pinning for `reqwest` outbound proxy sockets.

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use thiserror::Error;
use url::{Host, Url};

/// Default L1 TTL for validated DNS answers pinned by `SsrfSafeDnsResolver`.
pub const DNS_CACHE_TTL: Duration = Duration::from_secs(30);
/// Hard cap for in-memory DNS cache entries.
const MAX_DNS_CACHE_ENTRIES: usize = 1024;

/// Validation error returned when a target host fails anti-SSRF checks or DNS resolution.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DnsSafetyError {
    #[error("{0}")]
    ForbiddenHost(&'static str),
    #[error("target host resolves to private, loopback, or reserved IP")]
    ForbiddenPrivateIp,
    #[error("unable to resolve upstream target host")]
    ResolutionFailed,
}

/// Hostname lookup backend abstracted for deterministic unit testing of DNS rebinding.
#[async_trait::async_trait]
pub trait HostDnsLookup: Send + Sync + 'static {
    async fn lookup(&self, domain: &str) -> Result<Vec<SocketAddr>, std::io::Error>;
}

/// Production DNS lookup backed by `tokio::net::lookup_host`.
pub struct SystemDnsLookup;

#[async_trait::async_trait]
impl HostDnsLookup for SystemDnsLookup {
    async fn lookup(&self, domain: &str) -> Result<Vec<SocketAddr>, std::io::Error> {
        let addrs = tokio::net::lookup_host((domain, 0)).await?;
        Ok(addrs.map(|a| SocketAddr::new(a.ip(), 0)).collect())
    }
}

#[derive(Clone)]
enum CachedDnsOutcome {
    Allowed(Vec<SocketAddr>),
    ForbiddenPrivate,
    ResolutionFailed,
}

struct CachedDnsEntry {
    checked_at: Instant,
    outcome: CachedDnsOutcome,
}

/// Anti-SSRF DNS resolver implementing `reqwest::dns::Resolve` with L1 IP pinning.
/// Validates all resolved IPs as globally routable and pins them for `ttl` to close DNS rebinding.
#[derive(Clone)]
pub struct SsrfSafeDnsResolver {
    lookup: Arc<dyn HostDnsLookup>,
    cache: Arc<RwLock<HashMap<String, CachedDnsEntry>>>,
    ttl: Duration,
}

impl SsrfSafeDnsResolver {
    /// Creates a production resolver backed by the OS resolver with a 30 s L1 cache.
    pub fn system() -> Self {
        Self::with_lookup(Arc::new(SystemDnsLookup), DNS_CACHE_TTL)
    }

    /// Creates a resolver backed by a custom `HostDnsLookup` and cache TTL.
    pub fn with_lookup(lookup: Arc<dyn HostDnsLookup>, ttl: Duration) -> Self {
        Self {
            lookup,
            cache: Arc::new(RwLock::new(HashMap::new())),
            ttl,
        }
    }

    /// Resolves and validates `domain`, returning the pinned globally routable `SocketAddr`s.
    pub async fn resolve_domain(&self, domain: &str) -> Result<Vec<SocketAddr>, DnsSafetyError> {
        let lower = Self::normalize_domain(domain);
        if lower.is_empty() {
            return Err(DnsSafetyError::ResolutionFailed);
        }
        if let Ok(ip) = lower.parse::<IpAddr>() {
            return if Self::is_global_ip(ip) {
                Ok(vec![SocketAddr::new(ip, 0)])
            } else {
                Err(DnsSafetyError::ForbiddenPrivateIp)
            };
        }
        if Self::is_blocked_hostname(&lower) {
            return Err(DnsSafetyError::ForbiddenHost(
                "local or internal target host blocked",
            ));
        }

        if let Some(cached) = self.get_cached(&lower) {
            return Self::outcome_to_result(cached);
        }

        let outcome = match self.lookup.lookup(&lower).await {
            Ok(raw_addrs) => {
                let mut pinned = Vec::with_capacity(raw_addrs.len());
                let mut has_private = false;
                for addr in raw_addrs {
                    let ip = addr.ip();
                    if !Self::is_global_ip(ip) {
                        has_private = true;
                        break;
                    }
                    let normalized = SocketAddr::new(ip, 0);
                    if !pinned.contains(&normalized) {
                        pinned.push(normalized);
                    }
                }
                if has_private {
                    CachedDnsOutcome::ForbiddenPrivate
                } else if pinned.is_empty() {
                    CachedDnsOutcome::ResolutionFailed
                } else {
                    CachedDnsOutcome::Allowed(pinned)
                }
            }
            Err(_) => CachedDnsOutcome::ResolutionFailed,
        };

        self.put_cached(lower, outcome.clone());
        Self::outcome_to_result(outcome)
    }

    /// Rejects non-HTTP(S) schemes, non-global IP literals, and local/internal hostnames.
    pub fn validate_static_url(parsed: &Url) -> Result<(), DnsSafetyError> {
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(DnsSafetyError::ForbiddenHost(
                "unsupported target URL scheme",
            ));
        }
        match parsed.host() {
            Some(Host::Ipv4(ip)) if !Self::is_global_ipv4(ip) => Err(
                DnsSafetyError::ForbiddenHost("private, loopback, or reserved target IP blocked"),
            ),
            Some(Host::Ipv6(ip)) if !Self::is_global_ipv6(ip) => Err(
                DnsSafetyError::ForbiddenHost("private, loopback, or reserved target IP blocked"),
            ),
            Some(Host::Domain(domain)) => {
                let lower = Self::normalize_domain(domain);
                if Self::is_blocked_hostname(&lower) {
                    Err(DnsSafetyError::ForbiddenHost(
                        "local or internal target host blocked",
                    ))
                } else {
                    Ok(())
                }
            }
            Some(_) => Ok(()),
            None => Err(DnsSafetyError::ResolutionFailed),
        }
    }

    /// Returns `true` when `lower_domain` targets `localhost`, `*.localhost`, or `*.internal`.
    pub fn is_blocked_hostname(lower_domain: &str) -> bool {
        lower_domain == "localhost"
            || lower_domain.ends_with(".localhost")
            || lower_domain.ends_with(".internal")
    }

    /// Checks whether an IP address is globally routable per IANA RFC 6890.
    pub fn is_global_ip(ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v4) => Self::is_global_ipv4(v4),
            IpAddr::V6(v6) => Self::is_global_ipv6(v6),
        }
    }

    /// Checks whether an IPv4 address is globally routable per IANA RFC 6890.
    pub fn is_global_ipv4(ip: Ipv4Addr) -> bool {
        let octets = ip.octets();
        if octets[0] == 0 {
            return false; // 0.0.0.0/8 ("this network")
        }
        if ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_multicast() {
            return false;
        }
        if ip.is_documentation() || ip.is_broadcast() {
            return false;
        }
        if octets[0] == 100 && (octets[1] & 0b1100_0000) == 64 {
            return false; // 100.64.0.0/10 Shared Address Space (RFC 6598)
        }
        if octets[0] == 192 && octets[1] == 0 && octets[2] == 0 {
            return false; // 192.0.0.0/24 IETF Protocol Assignments
        }
        if octets[0] == 198 && (octets[1] & 0xfe) == 18 {
            return false; // 198.18.0.0/15 Benchmarking
        }
        if octets[0] >= 240 {
            return false; // 240.0.0.0/4 Reserved for Future Use + Broadcast
        }
        true
    }

    /// Checks whether an IPv6 address is globally routable per IANA RFC 6890.
    pub fn is_global_ipv6(ip: Ipv6Addr) -> bool {
        if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() {
            return false;
        }
        if let Some(v4) = ip.to_ipv4_mapped() {
            return Self::is_global_ipv4(v4);
        }
        let segs = ip.segments();
        if (segs[0] & 0xfe00) == 0xfc00 {
            return false; // fc00::/7 Unique Local
        }
        if (segs[0] & 0xffc0) == 0xfe80 {
            return false; // fe80::/10 Link-Local Unicast
        }
        if segs[0] == 0x2001 && segs[1] == 0x0db8 {
            return false; // 2001:db8::/32 Documentation
        }
        true
    }

    fn normalize_domain(domain: &str) -> String {
        domain
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim_end_matches('.')
            .to_ascii_lowercase()
    }

    fn outcome_to_result(outcome: CachedDnsOutcome) -> Result<Vec<SocketAddr>, DnsSafetyError> {
        match outcome {
            CachedDnsOutcome::Allowed(addrs) => Ok(addrs),
            CachedDnsOutcome::ForbiddenPrivate => Err(DnsSafetyError::ForbiddenPrivateIp),
            CachedDnsOutcome::ResolutionFailed => Err(DnsSafetyError::ResolutionFailed),
        }
    }

    fn get_cached(&self, domain: &str) -> Option<CachedDnsOutcome> {
        let guard = self.cache.read().ok()?;
        let entry = guard.get(domain)?;
        (entry.checked_at.elapsed() < self.ttl).then(|| entry.outcome.clone())
    }

    fn put_cached(&self, domain: String, outcome: CachedDnsOutcome) {
        if let Ok(mut guard) = self.cache.write() {
            if guard.len() >= MAX_DNS_CACHE_ENTRIES {
                guard.retain(|_, v| v.checked_at.elapsed() < self.ttl);
                if guard.len() >= MAX_DNS_CACHE_ENTRIES {
                    guard.clear();
                }
            }
            guard.insert(
                domain,
                CachedDnsEntry {
                    checked_at: Instant::now(),
                    outcome,
                },
            );
        }
    }
}

impl Resolve for SsrfSafeDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let this = self.clone();
        Box::pin(async move {
            let addrs = this
                .resolve_domain(name.as_str())
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            Ok(Box::new(addrs.into_iter()) as Addrs)
        })
    }
}
