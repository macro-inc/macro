use super::*;

fn headers(cache_control: &[&str]) -> http::HeaderMap {
    let mut h = http::HeaderMap::new();
    for v in cache_control {
        h.append(http::header::CACHE_CONTROL, v.parse().unwrap());
    }
    h
}

#[test]
fn cache_lifetimes_are_clamped() {
    assert_eq!(ttl(&headers(&[])), DEFAULT_TTL_SECS);
    assert_eq!(ttl(&headers(&["public, max-age=600"])), 600);
    assert_eq!(ttl(&headers(&["max-age=5"])), MIN_TTL_SECS);
    assert_eq!(ttl(&headers(&["max-age=99999999"])), MAX_TTL_SECS);
    assert_eq!(ttl(&headers(&["max-age=600", "no-store"])), MIN_TTL_SECS);
}

#[test]
fn well_known_urls_in_the_mcp_order() {
    let strs = |v: Vec<Url>| v.into_iter().map(String::from).collect::<Vec<_>>();
    let server = Url::parse("https://mcp.example.com/mcp").unwrap();
    assert_eq!(
        strs(well_known(&server, RESOURCE_SUFFIX, false)),
        [
            "https://mcp.example.com/.well-known/oauth-protected-resource/mcp",
            "https://mcp.example.com/.well-known/oauth-protected-resource",
        ]
    );
    let issuer = Url::parse("https://auth.example.com/tenant1").unwrap();
    let mut both = well_known(&issuer, OAUTH_AS_SUFFIX, false);
    both.extend(well_known(&issuer, OPENID_SUFFIX, true));
    assert_eq!(
        strs(both),
        [
            "https://auth.example.com/.well-known/oauth-authorization-server/tenant1",
            "https://auth.example.com/.well-known/openid-configuration/tenant1",
            "https://auth.example.com/tenant1/.well-known/openid-configuration",
        ]
    );
    let root = Url::parse("https://auth.example.com").unwrap();
    assert_eq!(
        strs(well_known(&root, OPENID_SUFFIX, true)),
        ["https://auth.example.com/.well-known/openid-configuration"]
    );
}

#[test]
fn a_resource_covers_its_server_or_a_parent_on_the_same_origin() {
    let server = Url::parse("https://mcp.example.com/a/mcp").unwrap();
    let covers_str = |r: &str| covers(&Url::parse(r).unwrap(), &server);
    assert!(covers_str("https://mcp.example.com/a/mcp"));
    assert!(covers_str("https://mcp.example.com/a/mcp/"));
    assert!(covers_str("https://mcp.example.com/a"));
    assert!(covers_str("https://mcp.example.com"));
    assert!(!covers_str("https://mcp.example.com/a/mc"));
    assert!(!covers_str("https://mcp.example.com/b"));
    assert!(!covers_str("https://other.example.com/a/mcp"));
    assert!(!covers_str("https://mcp.example.com:8443/a/mcp"));
}

#[test]
fn authorization_server_endpoints_must_be_https() {
    let raw = |token: &str| RawAuthServer {
        issuer: Some("https://auth.example.com".into()),
        authorization_endpoint: Some("https://auth.example.com/authorize".into()),
        token_endpoint: Some(token.into()),
        registration_endpoint: None,
        revocation_endpoint: None,
        userinfo_endpoint: None,
        scopes_supported: Vec::new(),
        response_types_supported: None,
        code_challenge_methods_supported: Some(vec!["S256".into()]),
        token_endpoint_auth_methods_supported: None,
        client_id_metadata_document_supported: false,
        authorization_response_iss_parameter_supported: false,
    };
    let ok = check_auth_server(
        "https://auth.example.com",
        raw("https://auth.example.com/token"),
    )
    .unwrap();
    assert_eq!(ok.token_endpoint_auth_methods, ["client_secret_basic"]);
    assert!(
        check_auth_server(
            "https://auth.example.com",
            raw("http://auth.example.com/token")
        )
        .is_err()
    );
    assert!(
        check_auth_server(
            "https://auth.example.com/",
            raw("https://auth.example.com/token")
        )
        .is_err(),
        "the issuer is compared as a string"
    );
}

fn discovered(challenged: &[&str], server: &[&str], auth_server: &[&str]) -> Discovered {
    let scopes = |s: &[&str]| s.iter().map(|x| Scope((*x).into())).collect::<Vec<_>>();
    let url = |s: &str| Url::parse(s).unwrap();
    Discovered {
        resource: ResourceMetadata {
            resource: "https://mcp.example.com/mcp".into(),
            authorization_servers: vec!["https://auth.example.com".into()],
            scopes_supported: scopes(server),
        },
        auth: AuthServerMetadata {
            issuer: "https://auth.example.com".into(),
            authorization_endpoint: url("https://auth.example.com/authorize"),
            token_endpoint: url("https://auth.example.com/token"),
            registration_endpoint: None,
            revocation_endpoint: None,
            userinfo_endpoint: None,
            scopes_supported: scopes(auth_server),
            token_endpoint_auth_methods: vec![],
            client_id_metadata_document_supported: false,
            iss_parameter_supported: false,
        },
        challenged: scopes(challenged),
    }
}

#[test]
fn offline_access_is_asked_only_when_offered_and_only_once() {
    let names = |d: Discovered| {
        d.default_scopes()
            .into_iter()
            .map(|s| s.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(discovered(&[], &["a"], &["a"])), ["a"]);
    assert_eq!(
        names(discovered(&[], &["a"], &["a", OFFLINE_ACCESS])),
        ["a", OFFLINE_ACCESS]
    );
    assert_eq!(
        names(discovered(
            &["b", OFFLINE_ACCESS],
            &["a"],
            &[OFFLINE_ACCESS]
        )),
        ["b", OFFLINE_ACCESS]
    );
}

fn clocked(now: u64) -> (Discovery, Arc<super::super::fakes::TestClock>) {
    let clock = Arc::new(super::super::fakes::TestClock(
        std::sync::atomic::AtomicU64::new(now),
    ));
    (Discovery::new(clock.clone()), clock)
}

fn set(clock: &super::super::fakes::TestClock, now: u64) {
    clock.0.store(now, std::sync::atomic::Ordering::SeqCst);
}

fn doc() -> ResourceMetadata {
    discovered(&[], &[], &[]).resource
}

#[test]
fn a_cached_document_expires_at_its_expiry() {
    let (d, clock) = clocked(1_000);
    d.put(&d.resources, "k".into(), MIN_TTL_SECS, doc());
    set(&clock, 1_000 + MIN_TTL_SECS - 1);
    assert!(d.hit(&d.resources, "k").is_some());
    set(&clock, 1_000 + MIN_TTL_SECS);
    assert!(d.hit(&d.resources, "k").is_none());
}

#[test]
fn a_full_cache_drops_only_what_has_expired_and_never_grows_past_its_cap() {
    let (d, clock) = clocked(1_000);
    for i in 0..MAX_CACHED - 2 {
        d.put(&d.resources, format!("live-{i}"), 1_000, doc());
    }
    d.put(&d.resources, "expired".into(), 100, doc());
    d.put(&d.resources, "at-expiry".into(), 200, doc());

    // Full: the two expired entries (one exactly at its expiry) make room.
    set(&clock, 1_200);
    d.put(&d.resources, "new".into(), 300, doc());
    assert!(d.hit(&d.resources, "new").is_some());
    assert!(d.hit(&d.resources, "live-0").is_some(), "live entries stay");
    // One slot is left, so the next document is kept too.
    d.put(&d.resources, "new-2".into(), 300, doc());
    assert!(d.hit(&d.resources, "new-2").is_some());
    // Full of live entries: nothing more is cached.
    d.put(&d.resources, "overflow".into(), 300, doc());
    assert!(d.hit(&d.resources, "overflow").is_none());
    assert!(d.hit(&d.resources, "live-0").is_some());
}
