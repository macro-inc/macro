---
pr: 7645
title: "fix(reminders): make the email reminder dialog responsive"
date: 2026-10-06
area: "reminders"
crates:
  - "web"
paths:
  - "apps/web/src/features/reminders/components/email-reminder-form.tsx"
  - "apps/web/src/features/reminders/views/email-reminder-composer-loading.test.tsx"
  - "apps/web/src/features/reminders/views/email-reminder-composer.tsx"
  - "apps/web/src/features/reminders/views/email-reminder-menu.tsx"
  - "apps/web/src/lib/queries/reminders/email-followup-query.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.ts"
  - "docs/AGENT_GUIDE/reminders.md"
severity: user-facing
source: backfilled
---

# fix(reminders): make the email reminder dialog responsive

[#7645](https://github.com/macro-inc/macro/pull/7645), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pressing H on an email currently opens an unstyled loading dialog before the time picker. Saving or removing a reminder also keeps the dialog open while unrelated email and list refreshes finish.

Render the full picker immediately and retain its input, focus, and chosen condition while the reminder lookup completes. Reuse fresh reminder collection data for existing reminders, preferring the newer cache timestamp, keep lookup failures and retry inside the picker, and enable writes once the lookup succeeds. Close on server confirmation and make undo available without waiting for navigation or background refreshes.

Validation:
- 47 reminder component/query tests pass, including slow lookup, retry, cache freshness, save/remove, and undo cases.
- TypeScript and `just check` pass.
- Browser verification with intercepted reminder requests: H opens the picker during a held lookup and preserves typed text/focus. With refreshes delayed five seconds, save and removal dismissed approximately 24 ms and 8 ms after confirmation. Verified reopening and inline retry without sending reminder writes to hosted data.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/reminders/views/email-reminder-composer-loading.test.tsx`
- `apps/web/src/lib/queries/reminders/email-followup-query.test.ts`
- `apps/web/src/lib/queries/reminders/email-followup.test.ts`

## Prior art

_not recorded_
