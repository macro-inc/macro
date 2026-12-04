# unfurl_service

Fetches link previews (title, description, image, favicon) for URLs pasted in
documents, chat and email, and proxies their images (`src/api/proxy.rs`). Both
accept user-supplied URLs, so both go through the SSRF-safe client in
`src/http_safety.rs`.

## Checks

- `cargo test -p unfurl_service`

## Gotchas

- Any change that fetches a user-supplied URL must go through
  `SsrfSafeHttpClient` in `src/http_safety.rs`: it blocks internal and private
  IPs, including after redirects, which a plain `reqwest::Client` would not.
- `MAX_REDIRECTS` (5) and response size limits are enforced per request, not
  globally; a new endpoint that fetches external content applies them itself.
- Every response of the `/proxy` route, errors included, gets `nosniff`
  and the image proxy's CSP from `sandbox_headers`. Keep both.
