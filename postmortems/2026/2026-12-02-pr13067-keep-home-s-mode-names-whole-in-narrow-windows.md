---
pr: 13067
title: "fix(desktop): keep Home's mode names whole in narrow windows"
date: 2026-12-02
area: "desktop"
crates:
  - "teammate"
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tabs.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/runner.ts"
  - "packages/teammate/behavior/capabilities/captcha/test/run.test.ts"
  - "packages/teammate/capabilities/git/index.ts"
  - "packages/teammate/capabilities/telemetry/index.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): keep Home's mode names whole in narrow windows

[#13067](https://github.com/macro-inc/macro/pull/13067), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-58: Home composer mode switch truncates Auto/Chat/Code labels in a narrow window

## Fix

Each option of Home's equal-width Auto/Chat/Code switch had a fixed 52px of icon and padding, so once the switch shrank with the composer the names were cut to "A… C… C…"; each option is now a container that drops its icon and most of its padding below 92px, keeping the names whole down to a 320px window (wide windows are unchanged). The native E2E suite gains a Home check at 420/400/360/320px and the restored size, and its fixture now serves the calendar time-zone read that main's app makes, which otherwise failed the suite before any UI check.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-58/evidence/after-native-e2e-smoke.log`: `PASS: Home mode switch shows Auto, Chat and Code in full at 420, 400, 360, 320px`. The suite then stops at the existing Calendar header check (`Choose month` cut off at 440px), which fails the same way without this change and is not touched here.
- **Checks:** `just check`, `bun run test -- src/components/ui/components/Tabs.test.tsx src/features/agents-view` (433 pass), `bun run type-check`, `bun run native:e2e:smoke`; `native:e2e:fixtures` (matrix selections test) and `native:e2e:check` (`developmentProxy.ts`) fail identically on main

## Prior art

_not recorded_
