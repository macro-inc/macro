---
pr: 986
title: "fix(infra): serve stored files other than passive media as sandboxed downloads"
date: 2026-12-11
area: "infra"
crates:
  - "infra"
paths:
  - "infra/package.json"
  - "infra/packages/shared/src/file_host_response.test.ts"
  - "infra/packages/shared/src/file_host_response.ts"
  - "infra/packages/shared/src/index.ts"
  - "infra/stacks/email-service/AGENTS.md"
  - "infra/stacks/email-service/s3-cloudfront-distribution.ts"
  - "infra/stacks/link-sharing/s3-cloudfront-distribution.ts"
severity: user-facing
source: written
---

# fix(infra): serve stored files other than passive media as sandboxed downloads

[#986](https://github.com/macro-inc/macro-internal/pull/986).

## Symptom

Opening a signed link to an uploaded SVG, HTML or XML file on
`location[-dev].macro.com`, or to such a mailed attachment on
`email-attachments[-dev].macro.com`, rendered it as a page there, and its
script ran as a `macro.com` page.

## Root cause

Both CloudFront distributions serve the stored bytes with the stored content
type, which the uploader or the sender of the mail chose, inline and with no
content security policy. Nothing limited what a browser would render, so a
file that is a script-bearing document ran on our domain; only an edge rule
stood in the way.

## Fix

A viewer-response CloudFront Function (`FILE_HOST_RESPONSE_FUNCTION`), on
both distributions and the call-recording route, leaves passive images,
audio, video and PDF inline and gives every other response `nosniff` and the
image proxy's sandboxing CSP; successful ones also download
(`Content-Disposition: attachment`, keeping a stored filename). It runs on
cache hits, so it covers files stored before it. The app reads stored files
with `fetch`, `<img>` and `<video>`, which ignore both headers.

## How it was found

Security review of the file hosts.

## Prevention

`infra/packages/shared/src/file_host_response.test.ts` (in `bun run --cwd
infra check`) runs the function on script-bearing, malformed, repeated and
missing types and on stored dispositions.

## Prior art

- [#689](https://github.com/macro-inc/macro-internal/pull/689) (open): the same type rules on the static file host's routes; this function generalizes them for the signed-URL hosts.
- [#11132](https://github.com/macro-inc/macro/pull/11132) postmortems/2026/2026-11-17-pr11132-give-favicon-proxy-responses-the-image-proxy-s.md: any route that serves bytes someone else chose needs `nosniff` and the sandboxing CSP on every response.
- [#816](https://github.com/macro-inc/macro-internal/pull/816) postmortems/2026/2026-12-10-pr816-serve-untyped-proxied-images-as-the-raster-type-they-are.md: an untyped or generic type must never be trusted to stay passive.
