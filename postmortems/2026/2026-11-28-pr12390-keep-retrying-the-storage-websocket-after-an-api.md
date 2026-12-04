---
pr: 12390
title: "fix(desktop): keep retrying the storage websocket after an API outage"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/websocket.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep retrying the storage websocket after an API outage

[#12390](https://github.com/macro-inc/macro/pull/12390), merged 2026-11-28.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-45: Storage websocket (/websocket) never reconnects after a ~40 s API outage

## Fix

The storage websocket stopped retrying after 20 refused attempts (about 40 s), and only a browser `online` or `visibilitychange` event revived it; neither fires when the API goes down while the device stays online. It now retries without limit (sign-out still closes it), with a wait that doubles from 2 s to a 16 s cap.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-45/evidence/after-unit-test.log`: the same test passes; the socket reconnects and reads OPEN once the API is back.
- **Checks:** `just check`, `bun run type-check` (apps/web), `bunx vitest run --project service-clients` (71 files, 744 tests). The native harness was not rerun: the retry policy is platform-independent and the unit test exercises it directly. The connection-gateway socket (Desktop Factory issue df-46) has the same retry cap in its own builder (`service-connection/websocket.ts`); its fix is the same change to that builder's options, so no shared helper is needed.

## Prior art

_not recorded_
