---
pr: 11759
title: "fix(desktop): serve notification settings in the native E2E fixture server"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
severity: internal
source: backfilled
---

# fix(desktop): serve notification settings in the native E2E fixture server

[#11759](https://github.com/macro-inc/macro/pull/11759), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-26: Linux E2E smoke and full fail: fixture server has no GET /notification/notification_settings/{channels,sections}

## Fix

The desktop app now fetches per-channel and per-section notification settings at startup, but the native E2E fixture server answered neither, so the harness's unhandled-request assertion failed smoke and full. This adds both GET endpoints to the fixture's bootstrap responses with empty lists (no overrides), typed with the generated `ListChannelNotificationSettingsResponse` and `ListSectionNotificationSettingsResponse`, plus a fixture-server test.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `~/state/factories/desktop-factory/log/queue/20261121-081007-3478` (this branch, 61ad7f5; copy in `evidence/after`): no unimplemented-fixture requests remain, and the online phase passes (`PASS: real UI, 4 metadata pages, and native control records`); links and notifications still pass and `compareRuns` reports nothing broken. Smoke and full still fail later, at `runner.ts:232` (native HTTP reachability before the simulated outage). That is a separate app bug that this fixture failure was hiding: `guardResponseDecoders` in `response-observers.ts` redefines `clone` on native responses, where `@tauri-apps/plugin-http` 2.5.9 already set it as non-configurable, so `platformFetch` throws `TypeError: Attempting to change configurable attribute of unconfigurable property.` (probe log and standalone repro in `evidence/after`). It is left for its own change.
- **Checks:** `just check`, `bun test tests/native/fixtures` (47 pass, including the new notification settings test); `native:e2e:check` fails only on a pre-existing error in `developmentProxy.ts`, which this branch does not touch

## Prior art

_not recorded_
