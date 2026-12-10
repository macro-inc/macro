---
pr: 816
title: "fix(crm): serve untyped proxied images as the raster type they are"
date: 2026-12-10
area: "crm"
crates:
  - "image_proxy_service"
paths:
  - "docs/agent-guide/crm.md"
  - "services/image_proxy_service/AGENTS.md"
  - "services/image_proxy_service/src/api/proxy.rs"
  - "services/image_proxy_service/src/api/proxy/test.rs"
  - "services/image_proxy_service/src/api/test.rs"
severity: user-facing
source: written
---

# fix(crm): serve untyped proxied images as the raster type they are

[#816](https://github.com/macro-inc/macro-internal/pull/816).

## Symptom

Once automatic company logos loaded through the image proxy, most of them
still showed the building icon. The proxy answered 415 for logos whose host
sends valid JPEGs with an empty `Content-Type` header.

## Root cause

`/proxy` trusts the upstream `Content-Type` against a fixed allowlist.
`extract_content_type` turned a missing header into `application/octet-stream`,
which was allowed, but a header that is present and empty stayed `""`, which
was not, so `UnsupportedMediaType` refused it. The unfurl proxy these logos
used to load through passed any type on and let the browser sniff the image.

## Fix

For a missing, empty or generic upstream type (`application/octet-stream`,
`binary/octet-stream`) the proxy reads the body's first bytes and serves the
raster type they show (PNG, JPEG, GIF, WebP, ICO or AVIF), else
`application/octet-stream`, which it already served for a missing or
octet-stream type, so nothing it served before is refused. The sniffer never
names SVG, HTML or any other text, so `nosniff` and the sandbox CSP keep their
meaning. Explicit allowed image types are unchanged, and the size limits apply
to the whole body. The type served for a generic upstream type is recorded on
the handler's span. The change covers every caller of `/proxy`, not only
company logos.

## How it was found

A dev walk of the company logo fix: favicon logos loaded while logos from the
enrichment provider's image host stayed blank, and the proxy logged 415 for
each of them.

## Prevention

`generic_proxy_serves_untyped_rasters_as_their_sniffed_type` drives the real
handler against a loopback upstream. It requires an empty-type JPEG and a
missing-type PNG to be served as their sniffed types (a multi-chunk body
intact); empty-type SVG, octet-stream HTML and an untyped BMP to be served as
`application/octet-stream` with `nosniff` and the sandbox CSP, without a retry;
the attempt after the retry without a User-Agent to be sniffed; an oversized
untyped body to get 422; and an explicit image type to stay unchanged. The
sniffer tests cover each raster signature and its non-matches (SVG, HTML, PDF,
WAV, HEIC).

## Prior art

- [#3628](https://github.com/macro-inc/macro/pull/3628): the same failure for `application/octet-stream`, fixed then by widening the allowlist.
- [#10433](https://github.com/macro-inc/macro/pull/10433): the allowlist, `nosniff` and sandbox CSP on every `/proxy` response; an inferred type must never be SVG or HTML.
- [#4416](https://github.com/macro-inc/macro/pull/4416): a refused media type triggers one retry without a User-Agent; sniffing runs inside each attempt so that retry still applies.
- [#780](https://github.com/macro-inc/macro-internal/pull/780): company logos moved from the unfurl proxy to the image proxy, which exposed this.
