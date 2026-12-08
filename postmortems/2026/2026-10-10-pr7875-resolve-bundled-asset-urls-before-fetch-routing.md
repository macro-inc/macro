---
pr: 7875
title: "fix(ios): resolve bundled asset URLs before fetch routing"
date: 2026-10-10
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/index.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(ios): resolve bundled asset URLs before fetch routing

[#7875](https://github.com/macro-inc/macro/pull/7875), merged 2026-10-10.

## Symptom

On iOS, Home details could fail to load and show the bundle-update toast on every launch.

## Root cause

The fetch proxy in `apps/web/src/index.tsx` tested the raw URL string for localhost, so relative bundled WASM requests went to native HTTP.

## Fix

Resolve URLs against `document.baseURI` before checking the transport condition. Relative bundled assets then use webview fetch.

## How it was found

The route preload reported that the Tauri scheme was unsupported.

## Prevention

No new regression test added.

## Prior art

None found.
