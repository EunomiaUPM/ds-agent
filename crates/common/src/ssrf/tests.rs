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

//! Unit tests for `SsrfSafeDnsResolver` (IPv4/IPv6 transition ranges, DNS pinning) and `SsrfSafeClient`.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::routing::get;
use axum::Router;
use tokio::net::TcpListener;
use ymir_core::client::ClientTrait;
use ymir_core::errors::Errors;
use ymir_core::types::http::{HttpBody, Method};

use crate::ssrf::{DnsSafetyError, HostDnsLookup, SsrfSafeClient, SsrfSafeDnsResolver};

struct SequenceLookup {
    answers: Mutex<Vec<Vec<IpAddr>>>,
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl HostDnsLookup for SequenceLookup {
    async fn lookup(&self, _domain: &str) -> Result<Vec<SocketAddr>, std::io::Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut guard = self.answers.lock().unwrap();
        let next = if guard.is_empty() {
            vec![]
        } else {
            guard.remove(0)
        };
        Ok(next.into_iter().map(|ip| SocketAddr::new(ip, 0)).collect())
    }
}

/// IPv6 transition, NAT64, Teredo, 6to4, site-local, and mapped/translated ranges are blocked.
#[test]
fn is_global_ipv6_blocks_transition_nat64_teredo_6to4_and_site_local_ranges() {
    for blocked in [
        "::",
        "::1",
        "::127.0.0.1",
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
        "::ffff:0:127.0.0.1",
        "64:ff9b::169.254.169.254",
        "64:ff9b:1::10.0.0.1",
        "100::1",
        "2001::1",
        "2001:db8::1",
        "2002:7f00:0001::1",
        "fc00::1",
        "fd12:3456:789a::1",
        "fe80::1",
        "fec0::1",
        "ff02::1",
    ] {
        let addr: Ipv6Addr = blocked.parse().expect(blocked);
        assert!(
            !SsrfSafeDnsResolver::is_global_ipv6(addr),
            "expected IPv6 {blocked} to be blocked"
        );
    }

    for allowed in ["2606:4700:4700::1111", "2001:4860:4860::8888"] {
        let addr: Ipv6Addr = allowed.parse().expect(allowed);
        assert!(
            SsrfSafeDnsResolver::is_global_ipv6(addr),
            "expected public IPv6 {allowed} to be allowed"
        );
    }
}

/// Pinned L1 cache prevents DNS rebinding to loopback within the TTL window.
#[tokio::test]
async fn resolver_pins_global_ip_and_blocks_rebinding_after_ttl() {
    let lookup = Arc::new(SequenceLookup {
        answers: Mutex::new(vec![
            vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))],
            vec![IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1))],
        ]),
        calls: AtomicUsize::new(0),
    });
    let resolver = SsrfSafeDnsResolver::with_lookup(lookup.clone(), Duration::from_millis(50));

    let first = resolver.resolve_domain("rebind.example.org").await.unwrap();
    assert_eq!(first[0].ip(), IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)));

    // Second call inside TTL keeps the pinned global IP without re-querying DNS.
    let second = resolver.resolve_domain("rebind.example.org").await.unwrap();
    assert_eq!(second, first);
    assert_eq!(lookup.calls.load(Ordering::SeqCst), 1);

    tokio::time::sleep(Duration::from_millis(65)).await;
    let err = resolver
        .resolve_domain("rebind.example.org")
        .await
        .unwrap_err();
    assert_eq!(err, DnsSafetyError::ForbiddenPrivateIp);
}

/// Strict `SsrfSafeClient` blocks loopback, cloud metadata, and non-HTTP schemes before connecting.
#[tokio::test]
async fn strict_client_blocks_private_targets_and_enforces_response_size_cap() {
    let strict = SsrfSafeClient::global();
    for forbidden in [
        "http://127.0.0.1:8080/secret",
        "http://169.254.169.254/latest/meta-data/",
        "http://[64:ff9b::a9fe:a9fe]/meta",
        "http://localhost:1200/admin",
    ] {
        let err = strict
            .request(Method::GET, forbidden, None, HttpBody::None)
            .await
            .unwrap_err();
        assert!(
            matches!(err, Errors::ForbiddenError { .. }),
            "expected ForbiddenError for {forbidden}, got {err:?}"
        );
    }

    let bad_scheme = strict
        .request(Method::GET, "file:///etc/passwd", None, HttpBody::None)
        .await
        .unwrap_err();
    assert!(matches!(bad_scheme, Errors::FormatError { .. }));

    // Bounded reader aborts oversized responses when private egress is explicitly allowed in tests.
    let app = Router::new().route("/huge", get(|| async { "x".repeat(4096) }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let local_client = SsrfSafeClient::new(true, false, Duration::from_secs(5));
    let small_ok = local_client
        .get_text_bounded(&format!("http://{addr}/huge"), None, 8192)
        .await
        .unwrap();
    assert_eq!(small_ok.len(), 4096);

    let too_large = local_client
        .get_text_bounded(&format!("http://{addr}/huge"), None, 1024)
        .await
        .unwrap_err();
    assert!(matches!(too_large, Errors::FormatError { .. }));
}
