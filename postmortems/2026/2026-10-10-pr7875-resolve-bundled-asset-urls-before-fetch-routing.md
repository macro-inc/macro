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
source: backfilled
---

# fix(ios): resolve bundled asset URLs before fetch routing

[#7875](https://github.com/macro-inc/macro/pull/7875), merged 2026-10-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On iOS, preloading Home entity details requests Loro WASM using a relative URL such as `/app/assets/loro_wasm_bg-….wasm`. The existing global fetch proxy checks the raw string for `localhost`, so it sends this bundled asset to native HTTP. That fails with `scheme tauri not supported`, rejects the route import, and triggers the recurring “A new version of Macro is ready” toast.

Resolve the URL against `document.baseURI` before applying the proxy's existing localhost bypass. The relative path then resolves to `tauri://localhost/app/assets/…` and uses webview fetch. Keep the proxy handler synchronous and return the selected transport promise directly; catch URL parsing errors and return a rejected promise. Forward the original request and options unchanged.

`platformFetch`, direct API-call routing, and the toast handler are unchanged. The final code change is confined to the existing startup proxy, plus a navigation-guide verification note.

Validation:
- Ran 17 routing checks against the actual startup proxy extracted from index.tsx. The original code fails on the relative WASM URL; the revised code passes. Checks cover iOS/Android asset origins, localhost dev assets, remote string/URL/Request inputs, request options, receiver and transport-promise identity preservation, existing localhost/loopback routing, browser behavior, malformed URL rejection, and unchanged transport rejection promises.
- Verified platformFetch is byte-for-byte unchanged from the base branch.
- `just check` and `git diff --check` pass.
- Existing safeFetch telemetry tests pass (2 tests).
- Verified the final non-async proxy on the physical iPhone through Inspect. In the same running bundle, the original proxy rejects the relative Loro WASM fetch with `scheme tauri not supported`; the patched proxy returns HTTP 200 and 3,269,100 bytes. After loading with the patch, bug-reports renders and the update toast is absent. This is an in-memory device check, not a deployment.

Audit: all five repository QC review perspectives passed with no blocking findings. Remaining limitations: the existing substring-based localhost predicate is unchanged; focused routing checks are a temporary source-extracted harness, not a committed CI test; Android/desktop were not exercised end to end. Required CI checks must pass before merging.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
