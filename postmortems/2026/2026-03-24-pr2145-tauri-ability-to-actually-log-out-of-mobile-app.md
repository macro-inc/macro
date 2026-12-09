---
pr: 2145
title: "fix[tauri]: ability to actually log out of mobile app"
date: 2026-03-24
area: "unknown"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/app/component/auth/LoginOptions.tsx"
  - "js/app/packages/core/auth/logout.ts"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/src-tauri/Cargo.toml"
severity: user-facing
source: enriched
---

# fix[tauri]: ability to actually log out of mobile app

[#2145](https://github.com/macro-inc/macro/pull/2145), merged 2026-03-24.

## Symptom

Logging out in the native mobile app did not fully sign the user out.

## Root cause

Mobile used the browser redirect logout path and could reuse an authentication session on the next sign-in.

## Fix

In `js/app/packages/core/auth/logout.ts`, call the logout endpoint via fetch on native mobile. Request an ephemeral session in `js/app/packages/app/component/auth/LoginOptions.tsx` and update the native plugin dependency that handles the session.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
