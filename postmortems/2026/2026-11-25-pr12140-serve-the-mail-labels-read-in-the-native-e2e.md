---
pr: 12140
title: "fix(desktop): serve the Mail labels read in the native E2E fixture"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/fixtures/server.test.ts"
  - "apps/web/tests/native/runner.ts"
severity: internal
source: backfilled
---

# fix(desktop): serve the Mail labels read in the native E2E fixture

[#12140](https://github.com/macro-inc/macro/pull/12140), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-38: Linux E2E smoke and full fail: fixture server has no GET /email/email/labels

## Fix

The strict native E2E fixture server had no handler for the Mail labels read (`GET /email/email/labels`), so this adds an empty, schema-typed `ListLabelsResponse` for it with a fixture test. It also returns the runner to Email after the Calendar header check, because the full suite's offline Noise step looks for Email's view tabs and timed out on the Calendar view.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/e2e-fixture-email-labels/evidence/after-smoke.log` and `after-full.log`: both exit 0. Full passes every step through the offline Noise/All checks and the offline reload, and no fixture error is recorded for the labels read.
- **Checks:** `just check`, the new `server.test.ts` labels test. `native:e2e:fixtures` fails one matrix fixture test (`autoJoinTeam` is null), which fails the same way on the base commit (`base-fixtures-unit-tests.log`). `native:e2e:check` fails in a file this PR doesn't touch (`developmentProxy.ts`, TS2367). This PR changes neither.

## Prior art

_not recorded_
