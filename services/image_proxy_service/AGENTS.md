# image_proxy_service

Renders remote images safely for authenticated callers: `/proxy` streams a
remote image URL through an SSRF-guarded fetch (10 MB cap, redirect cap,
timeouts, a browser-like User-Agent for strict WAFs), and `/logos?domain=` is a
bounded raster favicon cache. Resizing Macro's own images is
`image_optimizer`. Check: `just rust-test -p image_proxy_service`.

- `refuse_signed_scopes` wraps the whole app: every route fetches what its
  caller names, so no scoped agent credential reaches one.
- Never bypass either DNS guard (`src/api/proxy/resolver.rs` for `/proxy`, the
  stricter `src/outbound/resolver.rs` for logos); both reject internal
  addresses at connect time and before each redirect hop.
- Keep the generic proxy client compatible with its deployed contract; build
  the favicon client separately (strict guard, environment proxies disabled,
  trace propagation).
- Cache-miss favicon fetches stay behind the shared semaphore; hits bypass
  admission, and saturated misses return 503 without an unbounded queue.
- Serve only `ALLOWED_MEDIA_TYPES`, or a generic type's sniffed type (below).
  Every `/proxy` response gets `nosniff` and a sandboxing CSP
  (`sandbox_headers`), and SVG goes as an attachment, or it would run script on
  this origin. Never drop those headers or add types like HTML.
- A missing or generic upstream type (empty, octet-stream) is served as the
  raster type its leading bytes show (`sniff_raster`), else as
  `application/octet-stream`. Never let the sniffer name SVG, HTML or text.
