---
pr: 12772
title: "fix(crm): let any held merge close, return focus, document merging"
date: 2026-12-01
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-review.tsx"
  - "apps/web/src/features/crm/core/merge.ts"
  - "apps/web/src/features/crm/crm-action-items.ts"
  - "apps/web/src/features/crm/crm-merge-dialog.test.tsx"
  - "apps/web/src/features/crm/crm-merge-dialog.tsx"
  - "apps/web/src/features/crm/crm-merge.test.ts"
  - "apps/web/src/features/crm/crm-merge.tsx"
  - "apps/web/src/features/crm/queries/merges.test.ts"
  - "apps/web/src/features/crm/queries/merges.ts"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-crm-edits.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-crm-edits.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): let any held merge close, return focus, document merging

[#12772](https://github.com/macro-inc/macro/pull/12772), merged 2026-12-01.

## Symptom

A CRM merge held while online could leave the dialog stuck on Merging. Closing the dialog could leave keyboard focus on the page body.

## Root cause

The dialog only allowed a queued merge to close while offline and had no trigger for Kobalte to restore focus to.

## Fix

Propagate the queued state through the CRM merge commands and offer Close after a two-second hold. Return desktop focus to the source list after dismissal, preferring the surviving row after a merge.

## How it was found

_not recorded_

## Prevention

`crm/views/merge-dialog.test.tsx`, `crm-merge-dialog.test.tsx`, and `queries/merges.test.ts` cover held writes and focus return.

## Prior art

- [#12743](https://github.com/macro-inc/macro/pull/12743): Added offline closing and previously addressed merge dialog focus.
