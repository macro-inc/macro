---
pr: 7041
title: "fix(email): stars flashing during row actions"
date: 2026-09-26
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/primitives/row-action-state.test.tsx"
  - "apps/web/src/features/email-view/primitives/row-action-state.ts"
severity: user-facing
source: backfilled
---

# fix(email): stars flashing during row actions

[#7041](https://github.com/macro-inc/macro/pull/7041), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Starring or unstarring one email briefly dimmed every visible star because all row controls shared one pending boolean. Track the active row so only its controls show the pending state; unrelated stars retain their brightness and favorite state.

The mutation guard still prevents overlapping writes, clears after failures, and preserves the existing favorite/archive actions and transport selection. This follows the merged #7036.

## How it was found

_not recorded_

## Prevention

- Added a regression test using the real star button: it failed when an unrelated star became disabled, then passed with row-scoped pending state. Also covers duplicate-write protection and recovery after a failed mutation.
- 5 focused tests, TypeScript, and `just check` passed.
- Reproduced in-browser: all 38 rendered stars dimmed before the fix; only the clicked row dimmed afterward. No other favorite state changed. Restored the test email to its original state.

## Prior art

_not recorded_
