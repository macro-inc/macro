---
pr: 6200
title: "fix(auth): update auth to use gateway urls"
date: 2026-09-04
area: "auth"
crates:
  - "ai-editing-worker"
  - "web"
paths:
  - "apps/web/scripts/services.ts"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "services/ai-editing-worker/wrangler.toml"
severity: user-facing
source: enriched
---

# fix(auth): update auth to use gateway urls

[#6200](https://github.com/macro-inc/macro/pull/6200), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

The schema generator, desktop auth configuration, and AI editing worker used direct
service URLs.

## Fix

`apps/web/scripts/services.ts` and `apps/web/tauri/src-tauri/src/lib.rs` use gateway
auth URLs for development and production. `services/ai-editing-worker/wrangler.toml`
routes auth and contacts through the gateway.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
