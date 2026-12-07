---
pr: 236
title: "fix(tauri): prod build callback"
date: 2025-11-20
area: "tauri"
crates: []
paths:
  - "js/app/flake.lock"
  - "js/app/flake.nix"
  - "js/app/package.json"
  - "js/app/packages/app/vite.config.ts"
  - "js/app/src-tauri/src/lib.rs"
  - "js/app/src-tauri/tauri.conf.json"
severity: user-facing
source: enriched
---

# fix(tauri): prod build callback

[#236](https://github.com/macro-inc/macro/pull/236), merged 2025-11-20.

## Symptom

The Tauri production build generated an incorrect authentication callback URL.

## Root cause

The allowed URL scheme in the production build did not match the scheme required by the authentication callback.

## Fix

The production build's allowed scheme was corrected so the native callback handler could fire. The PR body records that the frontend still needed to route on `NavigatePayload`.

## How it was found

A production-build `NavigatePayload` log confirmed that the native callback handler was firing after the change.

## Prevention

No new regression test added.

## Prior art

None found.
