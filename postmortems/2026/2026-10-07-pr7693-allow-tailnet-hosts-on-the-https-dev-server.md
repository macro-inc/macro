---
pr: 7693
title: "fix(web): allow tailnet hosts on the HTTPS dev server"
date: 2026-10-07
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/scripts/dev-https.test.ts"
  - "apps/web/scripts/dev-https.ts"
severity: user-facing
source: backfilled
---

# fix(web): allow tailnet hosts on the HTTPS dev server

[#7693](https://github.com/macro-inc/macro/pull/7693), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

Opening the web dev server on a remote devbox over Tailscale is very slow. `https://<hostname>:<port>/app/` serves HTTP/1.1, because Vite drops HTTP/2 whenever `server.proxy` is set and `hostedDevProxy` sets it. The dev app is ~7.4k separate modules (97 MB), so the browser fetches them six connections at a time and pays a full round trip for each.

Measured from a laptop against a devbox at ~30 ms RTT, loading the app's static module graph:

| Path | Time |
| --- | --- |
| On the devbox itself | 2.1 s |
| `https://solaris:3007` (HTTP/1.1) | 46–49 s |
| Tailscale Serve, `https://solaris.<tailnet>.ts.net` (HTTP/2) | 5.5–9.5 s |

Tailscale Serve fixes the transport, but Vite's HMR websocket rejects any `Host` outside `server.allowedHosts`, and `devHttps` only allowed the machine hostname. Through Serve the HMR upgrade returned `400 Bad Request`, so live reload didn't work. Page and API requests were unaffected: Vite doesn't run the HTTP host check on its HTTPS server.

## Fix

- `devHttps` also allows `.ts.net`, the MagicDNS domain Tailscale Serve forwards as the `Host`.
- The HMR upgrade test is now a helper checked against three hosts: the machine hostname and a `*.ts.net` name upgrade, and an unrelated host is still rejected with 400.
- `apps/web/AGENTS.md` documents the Serve setup for remote devboxes.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run scripts/dev-https.test.ts`: 7/7 pass. With the one-line fix reverted, the `.ts.net` case fails with `expected 'HTTP 400' to be 'vite-hmr'`, the same response Serve got from a running dev server.
- On macOS, run this suite with Homebrew OpenSSL on `PATH`. The system LibreSSL signs the test certificate with a digest Node rejects (`CA signature digest algorithm too weak`); that failure exists on `main` too.
- Through Tailscale Serve on a real devbox: page, assets and the same-origin dev proxy respond (cross-origin proxy calls are still refused with 403). Before this change the HMR upgrade returned 400. I haven't re-run that end-to-end check with this branch's build.

## Prior art

_not recorded_
