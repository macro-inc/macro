---
pr: 7897
title: "fix(web): ignore late Tauri HTTP abort cleanup failures"
date: 2026-10-11
area: "web"
crates:
  - "web"
paths:
  - "apps/web/patches/%40tauri-apps%2Fplugin-http%402.5.9.patch"
  - "apps/web/src/lib/tauri/http-plugin.test.ts"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
severity: user-facing
source: enriched
---

# fix(web): ignore late Tauri HTTP abort cleanup failures

[#7897](https://github.com/macro-inc/macro/pull/7897), merged 2026-10-11.

## Symptom

The iOS client reported unhandled rejections saying a Tauri HTTP resource ID was invalid.

## Root cause

Abort cleanup in the HTTP plugin could try to cancel a native resource after it was already released.

## Fix

The web dependency patch handles failures from late abort cleanup calls. `package.json` applies it to the pinned Tauri HTTP plugin.

## How it was found

Application logs showed recurring unhandled rejections from the iOS HTTP plugin with invalid resource IDs.

## Prevention

`apps/web/src/lib/tauri/http-plugin.test.ts` covers the late-abort cleanup case.

## Prior art

None found.
