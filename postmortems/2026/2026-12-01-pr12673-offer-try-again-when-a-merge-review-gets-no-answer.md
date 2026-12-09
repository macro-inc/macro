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
source: enriched
---

# fix(crm): offer Try again when a merge review gets no answer

[#12673](https://github.com/macro-inc/macro/pull/12673), merged 2026-12-01.

## Symptom

A CRM merge review that lost its connection showed a refusal and offered no retry.

## Root cause

The merge client classified uncertain responses as `merge_unconfirmed`, but `merge-dialog.tsx` handled that code only for commits.

## Fix

The review path shows a load-failure message and a Try again action. Retrying fetches the review without implying that a merge was attempted.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/views/merge-dialog.test.tsx` and `apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts` cover retrying an unanswered review.

## Prior art

None found.
