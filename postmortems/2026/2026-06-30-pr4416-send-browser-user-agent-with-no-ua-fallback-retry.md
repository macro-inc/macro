---
pr: 4416
title: "fix(image-proxy): send browser User-Agent with no-UA fallback retry"
date: 2026-06-30
area: "image-proxy"
crates: []
paths:
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/mod.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs"
severity: user-facing
source: backfilled
---

# fix(image-proxy): send browser User-Agent with no-UA fallback retry

[#4416](https://github.com/macro-inc/macro/pull/4416), merged 2026-06-30.

## Symptom

Images proxied through `image-proxy-service` intermittently fail to load — most visibly the social/footer icons in some marketing emails (e.g. a NY Knicks email where Facebook/X/Instagram/TikTok/etc. all rendered as broken-image icons). The same HTML renders fine pasted into a browser, so it looked image-specific, but it's actually **host-specific**.

## Root cause

`reqwest` sends **no `User-Agent` header by default**, and `build_http_client()` never set one. Some origins (strict WAFs / bare nginx) return `403 Forbidden` to any request with a missing User-Agent. So every image on such a host fails through the proxy (upstream `403` → mapped to `502` → broken-image icon), while a real browser — which always sends a UA — loads them fine.

Reproduced with curl against the affected hosts:

| Host | no User-Agent | any User-Agent |
|---|---|---|
| `msgcdnassets.msg.com` (broken in the email) | `403` | `200` |
| `upload.wikimedia.org` | `403` | `200` |
| Akamai-fronted hosts (the working images in the same email) | `200` | `200` |

## Fix

- Send a browser-like `User-Agent` (shaped like Gmail's image proxy — a real browser string plus a proxy identifier) on the primary upstream fetch.
- **Fall back once to a no-UA request** when the upstream returns a non-2xx status or a non-image response, covering the rare hosts that do the reverse (reject browser UAs or serve a challenge page). Network/timeout/redirect errors are not retried, so genuinely-broken hosts don't pay double latency.
- Log the upstream status (and whether the UA was sent) on the failure path, so the next occurrence is a log lookup instead of an investigation.

Tested a spread of common hosts (Google, GitHub, imgur, twimg, Akamai, Wikimedia, msgcdnassets) for the dangerous reversal — works without a UA but blocked with one — and found none; adding a UA fixed 2 hosts and regressed 0.

Added a unit test covering which errors trigger the no-UA retry.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
