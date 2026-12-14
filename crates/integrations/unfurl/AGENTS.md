# unfurl

Link previews for email, CRM and `services/unfurl_service`: fetches a URL's meta
tags (title, description, image, favicon) with SSRF protections. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p unfurl_core -p unfurl_inbound -p unfurl_outbound`

## Gotchas

- `outbound/src/http_safety.rs` keeps this crate from being an SSRF vector
  against the internal network: read its doc comment before touching any
  outbound fetch path. Any change to URL validation or redirect handling must
  keep private and loopback IPs blocked.
