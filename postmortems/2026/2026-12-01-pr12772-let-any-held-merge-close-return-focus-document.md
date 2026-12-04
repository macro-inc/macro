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
source: backfilled
---

# fix(crm): let any held merge close, return focus, document merging

[#12772](https://github.com/macro-inc/macro/pull/12772), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Unit tests that fail without the change:
  - the dialog handing focus to the opener with the kept record after a merge, and with none otherwise;
  - the focus lock leaving the return to an opener that supplies one;
  - a merge held online showing its notice and Close after two seconds and still merging once;
  - Close staying through a reconnect until the merge answers;
  - the CRM edit helper reporting a queued write before it settles;
  - the merge commit passing the hold on;
  - the opener's row focus helper: the right-clicked row of a selection, the kept row, and the keyboard back on the list when neither row is listed;
  - the host handing `returnFocus` to the dialog.
- Guard test: no notice for a merge held under two seconds.
- The backend-free browser suite (`crm/browser-test/merge-review.browser.e2e.ts`) adds a merge held online on desktop and phone (notice after the delay, Close, merged once on release), and on desktop, focus landing on the kept row after a merge and on the opening row after Escape. Its fixture now holds online commits with `holdOnline=1` and reports holds the way the queue does.

## Prior art

_not recorded_
