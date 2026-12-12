//! The per-instance single-origin reverse proxy (Caddy).
//!
//! One backend origin the frontend points at via `VITE_LOCAL_BACKEND_ORIGIN`.
//! Path prefixes mirror the `serverHostLocal` keys in `servers.ts`; Caddy
//! `reverse_proxy` upgrades WebSockets transparently (connection-gateway,
//! websocket-service, sync-service). The `/static-file/*` block reproduces the
//! nginx CDN fan-out (S3 via LocalStack + the static-file service).
//!
//! The host-facing listener is HTTPS using a machine certificate signed by
//! the development CA in `infra/local/certs`. Local mode also stamps wildcard CORS on the generated
//! Caddyfile so any browser origin (`https://`, `*.localhost`, tunnels) can
//! call the proxy without updating every service allowlist.
//!
//! Browsers scope cookies by host and ignore the port, so every stack on one
//! machine name shares a cookie jar. Local mode therefore namespaces cookies
//! per instance at this proxy (see [`cookie_rewrites`]): services and the web
//! app keep their usual names, and no hostname, certificate, or redirect URI
//! depends on the instance.

use std::path::PathBuf;

use anyhow::{Context, Result};

use super::gen_compose::{caddyfile_path, tls_certs_dir};
use super::instance::{Instance, Port};
use super::{Mode, inventory};

/// The host-facing proxy origin. The local reverse proxy speaks HTTPS using
/// a machine certificate signed by the checked-in development CA.
pub fn url(instance: &Instance) -> String {
    format!("https://localhost:{}", instance.port(Port::Proxy))
}

/// WebSocket origin for the same proxy.
pub fn ws_url(instance: &Instance) -> String {
    format!("wss://localhost:{}", instance.port(Port::Proxy))
}

/// Path to the checked-in local CA. Pass to `curl --cacert` when probing the
/// proxy so health checks verify TLS instead of skipping it.
pub fn ca_pem() -> PathBuf {
    tls_certs_dir().join("ca.pem")
}

/// Extra curl arguments that trust the local proxy CA. Empty for `http://`.
pub fn curl_ca_args(url: &str) -> Vec<String> {
    if url.starts_with("https://") {
        vec!["--cacert".into(), ca_pem().display().to_string()]
    } else {
        Vec::new()
    }
}

/// Vite forwards only backend routes, leaving assets, SPA navigation and HMR
/// with the frontend. Keep inventoried service paths sourced from the same
/// inventory as Caddy; the remaining paths are this module's special routes.
pub fn frontend_path_prefixes() -> Vec<&'static str> {
    inventory::RUST_SERVICES
        .iter()
        .filter_map(|svc| svc.path_prefix)
        .chain([
            "/preview",
            "/scheduled-action",
            "/cognition",
            "/mcp",
            "/websocket",
            "/sync",
            "/i",
            "/lexical",
            "/ai-editing",
            "/static-file",
            "/local-storage",
            // Identity-provider logout. The dev server forwards only this
            // path; the proxy routes it to FusionAuth on the local stack.
            "/oauth2/logout",
        ])
        .collect()
}

/// Write the instance Caddyfile and return its path. Both local and dev keep a
/// single frontend origin; Local fans every inventory prefix to a local
/// container, while Dev fans Local-only prefixes (services that must not run
/// against shared-dev) to the deployed gateway. The static-file block also
/// differs (dev has no local LocalStack). With `static_frontend` the proxy also
/// serves the built app bundle at `/app`, making it the one origin for the
/// whole product.
pub fn write_caddyfile(instance: &Instance, mode: Mode, static_frontend: bool) -> Result<PathBuf> {
    let path = caddyfile_path(instance);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("creating proxy dir {}", dir.display()))?;
    }
    std::fs::write(&path, caddyfile(instance, mode, static_frontend))
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// Assemble the Caddyfile: the listener head (HTTPS + optional local CORS),
/// the generated per-service routes (from the inventory), the special
/// non-inventory routes, the mode's static-file block, the optional
/// static-frontend block, then the tail.
pub(super) fn caddyfile(instance: &Instance, mode: Mode, static_frontend: bool) -> String {
    let static_block = if mode.spec().static_files_via_localstack {
        STATIC_FILE_LOCAL
    } else {
        STATIC_FILE_DEV
    };
    let mailpit_block = if static_frontend && mode.spec().runs_local_infra {
        MAILPIT_ROUTE
    } else {
        ""
    };
    let frontend_block = if static_frontend {
        FRONTEND_STATIC.to_owned()
    } else {
        FRONTEND_VITE.replace("BACKEND_PREFIXES", &frontend_path_prefixes().join(" "))
    };
    let preview_block = if mode.spec().runs_local_infra {
        "\nhttps://*.preview.localhost:8443 {\n    tls internal\n    reverse_proxy agent_harness_service:8111\n}\n"
    } else {
        ""
    };
    // Wildcard CORS is a local-stack overlay: `run_local` / `stack up` stamp
    // it on Caddy so HTTPS and `*.localhost` origins work without touching
    // every service allowlist. `run_dev` still fans out to the shared-dev
    // gateway, so it keeps service CORS as-is.
    let cors_block = if mode == Mode::Local { LOCAL_CORS } else { "" };
    // `run_dev` keeps hosted-style cookies, which it shares with the dev gateway.
    let cookie_block = if mode == Mode::Local {
        cookie_block(instance)
    } else {
        String::new()
    };
    // Sync actively rejects unknown origins, including HTTPS machine names,
    // before upgrading a socket. Local CORS is owned by this proxy; normalize
    // only the local worker's upstream origin to its existing dev allowlist.
    let sync_origin = if mode == Mode::Local {
        "            header_up Origin http://localhost:3000\n"
    } else {
        ""
    };
    let special_routes = SPECIAL_ROUTES.replace("SYNC_ORIGIN_HEADER", sync_origin);
    // Same flag as the compose proxy joining the `auth` network
    // (`ModeSpec::runs_local_infra`): FusionAuth exists only on that stack.
    // `run_dev` still navigates to the localhost:3000 placeholder, and a
    // forwarded `/oauth2/logout` must not fall through to Vite.
    let oauth2_route = if mode.spec().runs_local_infra {
        oauth2_logout_route(instance, "fusionauth:9011")
    } else {
        OAUTH2_DEV_ROUTE.to_string()
    };
    let computer_gateway = if mode == Mode::Local {
        format!(
            "\nhttp://:{{$COMPUTER_GATEWAY_PORT}} {{\n{}{special_routes}{static_block}}}\n",
            service_routes(mode)
        )
    } else {
        String::new()
    };
    format!(
        "{CADDY_HEAD}{cookie_block}{cors_block}{routes}{special_routes}{oauth2_route}{mailpit_block}{static_block}{frontend_block}{CADDY_TAIL}{preview_block}{computer_gateway}",
        routes = service_routes(mode)
    )
}

/// One regex replacement on a header value, in the form Caddy and Go expect.
/// Caddy reads an empty replacement as "set the header to the pattern", so a
/// deletion replaces with `$1`, an empty capture group, rather than `""`.
#[derive(Debug, PartialEq, Eq)]
struct HeaderRewrite {
    find: String,
    replace: String,
}

impl HeaderRewrite {
    fn new(find: impl Into<String>, replace: impl Into<String>) -> Self {
        HeaderRewrite {
            find: find.into(),
            replace: replace.into(),
        }
    }
}

/// How this instance's cookies are renamed in the browser's jar, in the order
/// Caddy must apply them.
struct CookieRewrites {
    /// Applied to each `Set-Cookie` a service sends.
    set_cookie: Vec<HeaderRewrite>,
    /// Applied to the `Cookie` header before it reaches a service.
    cookie: Vec<HeaderRewrite>,
}

/// Cookies ignore ports, so a browser sends every stack the cookies of every
/// other stack on the same hostname. Give each instance a name prefix in the
/// browser, and only ever show a service its own cookies under their real name.
/// The prefix is keyed on the instance name, which stays put when a port base
/// moves, and goes after `__Host-` / `__Secure-`, which browsers enforce as
/// name prefixes. Instance names are `[a-z0-9_-]`, so they need no escaping.
///
/// Requests forward only this instance's cookies. Everything else is dropped:
/// other instances' cookies, nameless ones, and bare names, which come from
/// older stacks, a service's own host port, or the app's JavaScript (the
/// `login` hint, analytics). No service reads a cookie it didn't set, and a
/// bare copy would otherwise shadow the stack's own (cookie jars keep the last
/// cookie of a name).
fn cookie_rewrites(instance: &Instance) -> CookieRewrites {
    cookie_rewrites_for(instance, false)
}

/// [`cookie_rewrites`], plus the provider session cookie. Sign-out is the only
/// route that may see `fusionauth.*`: the provider sets it on its own port,
/// and logout clears that exact name.
fn logout_cookie_rewrites(instance: &Instance) -> CookieRewrites {
    cookie_rewrites_for(instance, true)
}

fn cookie_rewrites_for(instance: &Instance, provider_session: bool) -> CookieRewrites {
    let namespace = format!("macro-{}--", instance.name());
    let mut set_cookie = vec![
        // Every named cookie; a nameless one (no `=` before `;`) can't be
        // prefixed and no service sets one.
        HeaderRewrite::new("^([^=;]*)=", format!("{namespace}$1=")),
        HeaderRewrite::new(
            format!("^{namespace}__Host-"),
            format!("__Host-{namespace}"),
        ),
        HeaderRewrite::new(
            format!("^{namespace}__Secure-"),
            format!("__Secure-{namespace}"),
        ),
    ];
    let mut cookie = vec![
        // Give every cookie one `; ` in front: browsers join with `; `,
        // other clients may not.
        HeaderRewrite::new(";[ \\t]*", "; "),
        HeaderRewrite::new("^[ \\t]*", "; "),
        // Mark this instance's cookies with `;!`, which no cookie name or
        // value can contain, dropping the prefix.
        HeaderRewrite::new(format!("; (__Host-|__Secure-)?{namespace}"), ";!$1"),
    ];
    if provider_session {
        set_cookie.push(HeaderRewrite::new(
            format!("^{namespace}(fusionauth\\.)"),
            "$1",
        ));
        cookie.push(HeaderRewrite::new("; (fusionauth\\.[^;=]*)", ";!$1"));
    }
    cookie.extend([
        // Drop every unmarked cookie, then unmark.
        HeaderRewrite::new("(); [^;]*", "$1"),
        HeaderRewrite::new(";!", "; "),
        HeaderRewrite::new("()^; ", "$1"),
    ]);
    CookieRewrites { set_cookie, cookie }
}

/// Render cookie rewrites. `matcher` limits them to routes other than
/// `/oauth2/logout`, which has its own copy inside that handle. `defer`
/// applies the response side after `reverse_proxy` copies upstream headers.
fn render_cookie_directives(rewrites: &CookieRewrites, indent: &str, matcher: &str) -> String {
    let matcher = if matcher.is_empty() {
        String::new()
    } else {
        format!("{matcher} ")
    };
    let mut block = format!("{indent}header {matcher}{{\n");
    for HeaderRewrite { find, replace } in &rewrites.set_cookie {
        block.push_str(&format!(
            "{indent}    Set-Cookie \"{find}\" \"{replace}\"\n"
        ));
    }
    block.push_str(&format!("{indent}    defer\n{indent}}}\n"));
    for HeaderRewrite { find, replace } in &rewrites.cookie {
        block.push_str(&format!(
            "{indent}request_header {matcher}Cookie \"{find}\" \"{replace}\"\n"
        ));
    }
    block
}

fn cookie_block(instance: &Instance) -> String {
    let mut block = String::from("    @not_oauth2_logout not path /oauth2/logout\n");
    block.push_str(&render_cookie_directives(
        &cookie_rewrites(instance),
        "    ",
        "@not_oauth2_logout",
    ));
    block
}

/// Shared-dev gateway origin for Local-only inventory prefixes under `run-dev`.
/// Keep the path (no strip) — gateway tenants are mounted under this prefix.
const DEV_GATEWAY_ORIGIN: &str = "https://dev-gateway.macro.com";

/// The `/dss` paths `event_stream_service` serves, as the gateway routes them.
pub(super) const EVENT_STREAM_ROUTES: [&str; 2] = ["/dss/events/*", "/dss/webhook/events/stream"];
/// The compose service the event stream routes reach.
const EVENT_STREAM_TARGET: &str = "event_stream_service";

/// Generate the reverse-proxy routes for every inventoried service that exposes
/// a path prefix. The inventory is the single source, so adding a service's
/// proxy route is one field there — not a hand-edit here that can drift.
fn service_routes(mode: Mode) -> String {
    let mut out = String::new();
    for svc in inventory::RUST_SERVICES {
        let Some(prefix) = svc.path_prefix else {
            continue;
        };
        if svc.in_mode(mode) {
            out.push_str(&local_route_block(
                prefix,
                svc.compose_name,
                svc.is_websocket,
            ));
        } else if mode == Mode::Dev && svc.in_mode(Mode::Local) {
            // Local-only: do not start the binary against shared-dev, but keep
            // the single-origin proxy by fanning out to the deployed gateway.
            out.push_str(&dev_gateway_route_block(prefix, svc.is_websocket));
        }
    }
    // The event stream service keeps the storage service's `/dss` paths, as
    // the gateway routes them. Caddy puts these `handle` routes before
    // `handle_path /dss/*` (checked with `caddy adapt`); the path is kept,
    // since the service serves its routes under `/dss` too.
    for path in EVENT_STREAM_ROUTES {
        out.push_str(&format!(
            "    handle {path} {{\n        reverse_proxy {EVENT_STREAM_TARGET}:8080\n    }}\n"
        ));
    }
    for prefix in ["/preview", "/scheduled-action", "/cognition", "/mcp"] {
        if mode == Mode::Local {
            let matcher = matcher_name(prefix);
            out.push_str(&format!("    {matcher} path {prefix} {prefix}/*\n    handle {matcher} {{\n        reverse_proxy agent_harness_service:8080\n    }}\n"));
        } else {
            out.push_str(&dev_gateway_route_block(prefix, false));
        }
    }
    out
}

/// One Caddy route to a local service container (always on `:8080`). HTTP uses
/// `handle_path` (which strips the prefix); WebSocket needs the bare-prefix
/// `@matcher` + explicit strip so the frontend's trailing-slash-less connect URL
/// still matches. The target is the canonical compose service name, which always
/// resolves on the proxy's networks.
fn local_route_block(prefix: &str, target: &str, is_websocket: bool) -> String {
    if is_websocket {
        let m = matcher_name(prefix);
        format!(
            "    {m} path {prefix} {prefix}/*\n    handle {m} {{\n        uri strip_prefix {prefix}\n        reverse_proxy {target}:8080\n    }}\n"
        )
    } else {
        format!("    handle_path {prefix}/* {{\n        reverse_proxy {target}:8080\n    }}\n")
    }
}

/// Dev route to the shared gateway: keep the path prefix (gateway mounts are
/// prefixed) and set `Host` so TLS/SNI + ALB host routing work.
fn dev_gateway_route_block(prefix: &str, is_websocket: bool) -> String {
    let host = DEV_GATEWAY_ORIGIN
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    if is_websocket {
        let m = matcher_name(prefix);
        format!(
            "    {m} path {prefix} {prefix}/*\n    handle {m} {{\n        reverse_proxy {DEV_GATEWAY_ORIGIN} {{\n            header_up Host {host}\n        }}\n    }}\n"
        )
    } else {
        format!(
            "    handle {prefix}/* {{\n        reverse_proxy {DEV_GATEWAY_ORIGIN} {{\n            header_up Host {host}\n        }}\n    }}\n"
        )
    }
}

/// A Caddy named-matcher token from a path prefix (drop the slash; hyphens →
/// underscores so it's a single bare token).
fn matcher_name(prefix: &str) -> String {
    format!("@{}", prefix.trim_start_matches('/').replace('-', "_"))
}

/// Caddy listens on `{$PROXY_PORT}` (set in the compose service env) with the
/// generated machine certificate. Automatic HTTP→HTTPS redirects stay off —
/// this port is HTTPS-only. The per-service routes (generated from the
/// inventory), the special routes, the static-file block, and the closing
/// brace follow.
const CADDY_HEAD: &str = r#"# GENERATED by `cargo x` — do not edit.
{
    auto_https disable_redirects
    admin off
}

:{$PROXY_PORT} {
    tls /etc/caddy/certs/server.pem /etc/caddy/certs/server-key.pem
    # Caddy requires the block body on its own lines (no single-line `{ ... }`).
"#;

/// Reflect any `Origin` on the local proxy. Preflight is answered here so
/// OPTIONS never depends on a service CORS layer.
///
/// Do not `header { -Access-Control-* }` at site scope: Caddy's `-Field`
/// is a deferred delete of the final response, so it also strips the
/// headers this overlay sets. `defer` applies our replacements after
/// `reverse_proxy` copies upstream CORS, overwriting them.
/// Leave exposed headers to the upstream service: `*` is not a wildcard
/// for credentialed requests and would hide headers such as `Retry-After`.
const LOCAL_CORS: &str = r#"    @cors header Origin *
    header @cors {
        Access-Control-Allow-Origin "{http.request.header.Origin}"
        Access-Control-Allow-Credentials true
        Access-Control-Max-Age 86400
        Vary Origin
        defer
    }
    @cors_preflight {
        method OPTIONS
        header Origin *
    }
    handle @cors_preflight {
        header Access-Control-Allow-Origin "{http.request.header.Origin}"
        header Access-Control-Allow-Credentials true
        header Access-Control-Allow-Methods "GET, HEAD, POST, PUT, PATCH, DELETE, OPTIONS"
        header Access-Control-Allow-Headers "{http.request.header.Access-Control-Request-Headers}"
        header Access-Control-Max-Age 86400
        header Vary Origin
        respond 204
    }
"#;

/// Paths the FusionAuth 1.62.1 logout page requests.
///
/// `web/templates/oauth2/logout.ftl` imports `web/templates/_helpers.ftl`.
/// The `head` macro links `/css/font-awesome-4.7.0.min.css`,
/// `/css/entrypoints/fusionauth-hosted.css`, `/js/prime-min-1.7.0.js`,
/// `/js/Util.js`, `/js/oauth2/LocaleSelect.js`, and the `/images/` favicons.
/// The `footer` macro, which logout also calls, uses `/images/footer-logo.svg`.
/// `progressBar` is inline and adds no path. The app serves its build under
/// `/app` and its dev public files are not in these trees, so the prefixes
/// do not overlap a frontend route. `/oauth2/*`, `/admin/*`, and `/` are
/// not forwarded. `/admin/single-logout` is one of the logout iframes and
/// is not required for the session to end.
const FUSIONAUTH_LOGOUT_ASSETS: &str = "/css /css/* /js /js/* /images /images/*";

/// FusionAuth's logout page, plus the static assets that page loads. The
/// provider session cookie is forwarded on `/oauth2/logout` only. Paths are
/// not stripped: FusionAuth serves them at the same URL.
fn oauth2_logout_route(instance: &Instance, upstream: &str) -> String {
    let cookies = render_cookie_directives(&logout_cookie_rewrites(instance), "        ", "");
    format!(
        "    @oauth2 path /oauth2/logout\n    \
         handle @oauth2 {{\n\
         {cookies}        \
         reverse_proxy {upstream} {{\n            \
         header_up X-Forwarded-Proto {{http.request.scheme}}\n            \
         header_up X-Forwarded-Host {{http.request.host}}\n            \
         header_up X-Forwarded-Port {{http.request.port}}\n        \
         }}\n    }}\n    \
         @fusionauth_assets path {FUSIONAUTH_LOGOUT_ASSETS}\n    \
         handle @fusionauth_assets {{\n        \
         reverse_proxy {upstream} {{\n            \
         header_up X-Forwarded-Proto {{http.request.scheme}}\n            \
         header_up X-Forwarded-Host {{http.request.host}}\n            \
         header_up X-Forwarded-Port {{http.request.port}}\n        \
         }}\n    }}\n"
    )
}

/// `run_dev` has no local FusionAuth. Sign-out there still uses the
/// localhost:3000 placeholder. This answers a forwarded `/oauth2/logout` so
/// it does not fall through to Vite.
const OAUTH2_DEV_ROUTE: &str = r#"    @oauth2 path /oauth2/logout
    handle @oauth2 {
        respond 404
    }
"#;

/// Routes for services that aren't in the Rust inventory (external / base-compose
/// services on their own ports), so they can't be generated from it. The
/// WebSocket routes match the bare prefix too (the frontend connects without a
/// trailing slash, which `handle_path /x/*` would miss).
const SPECIAL_ROUTES: &str = r#"    @websocket path /websocket /websocket/*
    handle @websocket {
        uri strip_prefix /websocket
        reverse_proxy websocket-service:6969
    }
    @sync path /sync /sync/*
    handle @sync {
        uri strip_prefix /sync
        reverse_proxy sync-service:8787 {
SYNC_ORIGIN_HEADER        }
    }
    # Analytics/telemetry proxy worker (PostHog and OTLP traces/logs).
    # No prefix strip: the worker itself routes on the /i/{ph,dd,otlp} prefix,
    # and it listens on 8098, not the :8080 the generated routes assume.
    # Set CF-Connecting-IP (absent without Cloudflare's edge in front) so the
    # worker's rate-limit keying has a client IP instead of erroring.
    handle /i/* {
        reverse_proxy analytics-proxy:8098 {
            header_up CF-Connecting-IP {http.request.remote.host}
        }
    }
    handle_path /lexical/* {
        reverse_proxy lexical-service:8096
    }
    handle_path /ai-editing/* {
        reverse_proxy ai-editing-worker:8933
    }
"#;

const MAILPIT_ROUTE: &str = r#"    # Mailpit serves itself under /mailpit (MP_WEBROOT), so no prefix strip —
    # this is how a headless stack reads its passwordless login codes.
    handle /mailpit/* {
        reverse_proxy mailpit:8025
    }
    redir /mailpit /mailpit/ 308

"#;

/// Local: /api and /internal go to the service, everything else to the S3 bucket
/// via LocalStack (mirrors infra/local/nginx/static-file-cdn.conf).
const STATIC_FILE_LOCAL: &str = r#"    handle_path /local-storage/* {
        # A link signed for the CDN (received email attachments): there is no
        # CDN here, and LocalStack reads its `Signature` and `Expires` as an
        # S3 query signature it then refuses.
        @cdn_signed query Key-Pair-Id=*
        uri @cdn_signed query {
            -Signature
            -Expires
            -Key-Pair-Id
        }
        reverse_proxy localstack:4566
    }
    handle_path /static-file/* {
        # Keep service dispatch before the S3 rewrite inside this exclusive handle.
        route {
            @svc path /api/* /internal/*
            reverse_proxy @svc static-file-service:8080
            rewrite * /static-file-storage{uri}
            reverse_proxy localstack:4566
        }
    }
"#;

/// Dev: no local LocalStack — route all static-file paths through the local
/// static-file-service (which is pointed at dev S3).
const STATIC_FILE_DEV: &str = r#"    handle_path /static-file/* {
        reverse_proxy static-file-service:8080
    }
"#;

/// Headless mode: the proxy serves the built app bundle (mounted at
/// `/srv/frontend` — see `gen_compose::add_proxy_service`). The bundle is built
/// with `base: /app`, so URL space `/app/*` maps onto the dist root after the
/// prefix strip; unknown paths fall back to `index.html` (SPA routing). Caddy
/// sorts `redir` before `handle_path`, so the exact-path redirects win first.
const FRONTEND_STATIC: &str = r#"    redir / "/app/?{query}" 302
    redir /app /app/ 308
    handle_path /app/* {
        root * /srv/frontend
        try_files {path} /index.html
        file_server
    }
"#;

const CADDY_TAIL: &str = r#"
}
"#;

/// Catch only non-backend paths, including Vite assets and HMR upgrades.
/// Forward the original Host so Vite enforces its allowlist: the detected
/// machine name and Tailscale MagicDNS (`.ts.net`) names.
const FRONTEND_VITE: &str = r#"    handle {
        # Bare HTTP service prefixes have no handler. Do not send them to
        # Vite, whose backend proxy would send them straight back here.
        @backend_root path BACKEND_PREFIXES
        respond @backend_root 404
        reverse_proxy host.docker.internal:{$VITE_PORT} {
            # Vite loads many modules concurrently. Bound Docker-to-host
            # connections so the burst cannot exhaust the host listener and
            # fail module imports with dial timeouts / 502s.
            transport http {
                max_conns_per_host 16
            }
        }
    }
"#;

#[cfg(test)]
mod test;
