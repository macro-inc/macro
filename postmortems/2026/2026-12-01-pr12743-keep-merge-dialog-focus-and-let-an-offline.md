---
pr: 12743
title: "fix(crm): keep merge dialog focus and let an offline confirm close"
date: 2026-12-01
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-review.tsx"
  - "apps/web/src/features/crm/crm-merge-dialog.test.tsx"
  - "apps/web/src/features/crm/crm-merge-dialog.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): keep merge dialog focus and let an offline confirm close

[#12743](https://github.com/macro-inc/macro/pull/12743), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Unit tests fail without the change:
  - focus at each step;
  - Try again or Close after a review;
  - the confirm while it runs and when its review stays;
  - focus after a late review answer, and after Show more runs out;
  - the offline notice, Close, and the merge still announced once;
  - coming back online with the dialog open;
  - the toasts after closing;
  - the host clearing the selection once, and naming nothing to another account.
- A guard test keeps the online in-flight confirm unclosable.
- The backend-free browser test (`crm/browser-test/merge-review.browser.e2e.ts`) mounts the real dialog:
  - desktop keyboard: Enter, Tab staying inside, Escape closing;
  - desktop and phone: a confirm made offline being closed and merging once, and a refusal after closing showing its toast.
  The new browser tests fail without the change.

## Prior art

_not recorded_
