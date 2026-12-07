---
pr: 4665
title: "fix linux desktop TLS backend packaging"
date: 2026-07-09
area: "unknown"
crates: []
paths:
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix linux desktop TLS backend packaging

[#4665](https://github.com/macro-inc/macro/pull/4665), merged 2026-07-09.

## Symptom

The Linux desktop webview could not establish HTTPS connections.

## Root cause

The packaged runtime lacked a GIO TLS backend.

## Fix

`nix/tauri-desktop.nix` includes `glib-networking` in the runtime. The desktop wrapper exposes its module path through `GIO_EXTRA_MODULES`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
