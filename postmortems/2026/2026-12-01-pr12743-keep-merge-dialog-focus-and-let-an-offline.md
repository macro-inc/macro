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
source: enriched
---

# fix(crm): keep merge dialog focus and let an offline confirm close

[#12743](https://github.com/macro-inc/macro/pull/12743), merged 2026-12-01.

## Symptom

Keyboard focus could fall behind the CRM merge dialog during a step change. A merge confirmed offline left the dialog stuck on Merging.

## Root cause

Each step could remove the focused control. A queued offline confirmation also disabled navigation without providing a close control.

## Fix

Give each step a focus target in `crm-merge-dialog.tsx`, including the dialog itself during a pending write. Allow closing a queued offline confirmation, and retain its eventual result notification.

## How it was found

_not recorded_

## Prevention

Cover step focus and offline confirmation in `crm-merge-dialog.test.tsx`, `views/merge-dialog.test.tsx`, and `merge-review.browser.e2e.ts`.

## Prior art

None found.
