---
pr: 10875
title: "fix(desktop): tell the user when a document cannot be created from the Create menu"
date: 2026-11-16
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/lib/i18n/locales/en/create.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): tell the user when a document cannot be created from the Create menu

[#10875](https://github.com/macro-inc/macro/pull/10875), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/10873

## Fix

The Create menu's document, snippet, canvas and code actions dropped a failed create silently (the launcher only closed its loading pane). Each now shows a failure toast ("Could not create the document", etc.), the same way database and form creation already do.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/fix-10873-offline-doc/evidence/after-unit.txt` (22 files, 230 tests pass in `src/features/command` and `src/lib/i18n`); native Linux run of the same offline-create scenario on this branch, `/home/eric/state/factories/desktop-factory/log/fixes/fix-10873-offline-doc/evidence/native-after/run.txt`, shows the toast at +300 ms and +2 s, then it auto-dismisses.
- **Checks:** `just check`, `bun type-check` (apps/web), `bun run test -- src/features/command/ src/lib/i18n`. New English strings only; other languages follow in the periodic translation update.

## Prior art

_not recorded_
