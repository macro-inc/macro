---
pr: 12673
title: "fix(crm): offer Try again when a merge review gets no answer"
date: 2026-12-01
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-review.html"
  - "apps/web/src/features/crm/browser-test/merge-review.tsx"
  - "apps/web/src/features/crm/queries/merges.test.ts"
  - "apps/web/src/features/crm/queries/merges.ts"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): offer Try again when a merge review gets no answer

[#12673](https://github.com/macro-inc/macro/pull/12673), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The merge client already reads any failure without a merge code (a dropped connection, a gateway 5xx) as `merge_unconfirmed`. The dialog handled that code on a commit but not on a review, which fell through to the generic refusal.
- A review that gets no answer now shows "We couldn't load the review. Try again." with "Nothing has changed." beneath, and its footer offers Try again instead of Close, for companies and people alike. Try again fetches the review again.
- This follows the precedent of `merge_availability_unknown`, the merge flag lookup that can't be read: the review offers Try again, and a confirm keeps its review. A confirm that gets no answer already kept its review and asked to merge again under the same request key, so it is unchanged; the new browser test covers it.
- Refusals the server sends (permission, archived, already merged, and the rest) keep their own message and Close.
- After a confirm that got no answer, which may have merged, a refused or unanswered review no longer says "Nothing has changed." beneath it: the earlier confirm may have changed everything. Try again, or the server's refusal (already merged, for one), says what happened.
- Answers that come back without a merge code (a 500 storage error, for example) are read the same way as a lost answer, so their review also offers Try again rather than the generic refusal.

## How it was found

_not recorded_

## Prevention

- Unit tests for the dialog (companies and people) fail without the change; a query test pins the review side of the "no merge code" mapping.
- A new backend-free browser test, `crm/browser-test/merge-review.browser.e2e.ts`, mounts the real dialog over scripted answers on desktop (1280) and phone (390, touch): a review and then a confirm that get no answer, a review of people that gets none, and a refused review keeping its message.

## Prior art

_not recorded_
