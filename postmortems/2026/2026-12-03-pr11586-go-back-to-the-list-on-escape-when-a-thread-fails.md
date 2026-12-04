---
pr: 11586
title: "fix(email): go back to the list on Escape when a thread fails to load"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.test.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
severity: user-facing
source: backfilled
---

# fix(email): go back to the list on Escape when a thread fails to load

[#11586](https://github.com/macro-inc/macro/pull/11586), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Fixes https://github.com/macro-inc/macro/issues/11581

## Fix

The thread view registered its Escape hotkey only when the thread's content rendered, so the load-error page had no Escape handler. `EmailDetailView` now registers Escape when the view mounts; a rendered thread still unwinds its own state first through the cancel handler it passes in.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/email-err-escape/evidence/after2.log`: the same native run returns to `#/mail` on the first Escape, online and offline. An earlier run (`/home/eric/state/factories/desktop-factory/log/fixes/email-err-escape/evidence/after.log`) needed two presses online because the first came while the app was still loading. Unit test: `/home/eric/state/factories/desktop-factory/log/fixes/email-err-escape/evidence/after-unit.log` (2 passed).
- **Checks:** `just check`, `bun run type-check`, `bun run test src/features/email-view src/features/block-email src/features/email-thread` (70 files, 523 tests)

## Prior art

_not recorded_
