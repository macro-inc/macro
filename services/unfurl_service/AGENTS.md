# unfurl_service

Fetches link previews (title, description, image, favicon) for URLs pasted in
documents, chat and email, and proxies images for our own services
(`src/api/proxy.rs`; none calls it today, as the CRM's logo import uses
`image_proxy_service`). Both accept user-supplied URLs, so both go through
the SSRF-safe client in `src/http_safety.rs`.

## Checks

- `just rust-test -p unfurl_service`

## Gotchas

- Any change that fetches a user-supplied URL must go through
  `SsrfSafeHttpClient` in `src/http_safety.rs`: it blocks internal and private
  IPs, including after redirects, which a plain `reqwest::Client` would not.
- `MAX_REDIRECTS` (5) and response size limits are enforced per request, not
  globally; a new endpoint that fetches external content applies them itself.
- Every route fetches from our own address, which other hosts may trust:
  `/unfurl` and `/unfurl/bulk` admit only a signed-in user or a service
  acting for one (`UserOrInternal`, and `refuse_signed_scopes` turns away
  scoped agent credentials), `/proxy` only our services (`InternalOnly`).
  User API keys and bot tokens are refused: checking them needs a database
  this service lacks. Browsers load remote images through
  `image_proxy_service`, never `/proxy`. A new route takes one of these
  layers.
- Every response of the `/proxy` route, errors included, gets `nosniff`
  and the image proxy's CSP from `sandbox_headers`. Keep both.
