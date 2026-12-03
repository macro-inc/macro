# unfurl

## What it is

Shared infrastructure for link previews, used by email and CRM — a hex crate
for URL unfurling: fetches a URL's meta tags (title, description, image,
favicon) with SSRF protections.

## Start here

- `core/src/service.rs`: the unfurl workflow.
- `outbound/src/http_safety.rs`: URL validation and private-IP blocking —
  read before touching any outbound fetch path, it's what keeps this crate
  from being an SSRF vector against the internal network.
- `outbound/src/reqwest_fetcher.rs`: the real HTTP fetcher.
- `inbound/src/axum_router.rs`: HTTP routes.

## Scope

- Owns: fetching and parsing a URL's unfurl metadata.
- Not here: rendering the unfurl card in the UI, or caching it long-term.

## Boundaries

- Depends on: `scraper`, `reqwest`.
- Used by: `services/unfurl_service`, `services/email_service`, `crates/databases/crm`.

## Checks

- `cargo test -p unfurl_core -p unfurl_inbound -p unfurl_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- Any change to URL validation or redirect handling must keep private/loopback
  IPs blocked — see `outbound/src/http_safety.rs`'s doc comment.

## Related

- Rules: `.agents/rules/rust/security.md`
