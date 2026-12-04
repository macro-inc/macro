# unfurl

Link previews for email, CRM and `services/unfurl_service`: fetches a URL's meta
tags (title, description, image, favicon) with SSRF protections.

## Checks

- `cargo test -p unfurl`

## Gotchas

- `src/outbound/http_safety.rs` keeps this crate from being an SSRF vector
  against the internal network: read its doc comment before touching any
  outbound fetch path. Any change to URL validation or redirect handling must
  keep private and loopback IPs blocked.
