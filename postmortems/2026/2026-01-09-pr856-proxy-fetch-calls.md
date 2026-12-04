---
pr: 856
title: "fix(tauri): proxy fetch calls"
date: 2026-01-09
area: "tauri"
crates: []
paths:
  - "js/app/packages/app/index.tsx"
severity: user-facing
source: enriched
---

# fix(tauri): proxy fetch calls

[#856](https://github.com/macro-inc/macro/pull/856), merged 2026-01-09.

## Symptom

Requests from generated API clients in the Tauri app bypassed the Rust networking layer.

## Root cause

Generated clients used the global `window.fetch`, which was not routed through `platformFetch` in `js/app/packages/app/index.tsx`.

## Fix

`index.tsx` proxies `window.fetch` through `platformFetch` for requests outside localhost. Localhost requests retain the original fetch, preserving development hot reload.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
