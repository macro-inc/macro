---
pr: 11585
title: "fix(desktop): close settings in one step after switching settings pages"
date: 2026-11-20
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/SettingsState.close.test.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.test.tsx"
  - "apps/web/src/lib/core/constant/SettingsState.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): close settings in one step after switching settings pages

[#11585](https://github.com/macro-inc/macro/pull/11585), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/11582

## Fix

Each settings page visited pushes its own entry in the settings split's history, and `closeSettings` went back a single entry, so Ctrl+; and Escape stepped through every visited settings page. It now uses the split's `goBackTo` to jump to the nearest entry that is not settings, and still falls back to the default route when settings was the first view in the split.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/settings-close-history/evidence/after-native.log` (report `/home/eric/state/factories/desktop-factory/log/fixes/settings-close-history/evidence/after/report.json`): the same flow. The first Ctrl+; after visiting three settings pages returns to `#/mail` in both rounds, and the first Escape returns to `#/mail`. The no-page-change control is unchanged.
- **Checks:** `just check`, `bun run type-check` (apps/web), the new `SettingsState.close.test.tsx` (real split router and layout manager; fails before, passes after: `/home/eric/state/factories/desktop-factory/log/fixes/settings-close-history/evidence/after-unit.log`), and `bunx vitest run src/lib/core/constant src/features/settings src/components/app/split-layout src/components/app/GlobalHotkeys` (106 files, 780 tests passed: `/home/eric/state/factories/desktop-factory/log/fixes/settings-close-history/evidence/after-suites.log`)
- **CI:** `CI gate` passed on 2540ce3. The first run had one unrelated failure, `Web App / Functional Tests` › `whatsapp-linked.spec.ts:2111` (`route.fetch: socket hang up`), and the PR privacy check timed out reaching the GitHub API; both passed on one rerun of the failed jobs.

## Prior art

_not recorded_
