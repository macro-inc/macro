---
pr: 10736
title: "fix(email): show a search state, not the tutorial row and Load More"
date: 2026-11-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): show a search state, not the tutorial row and Load More

[#10736](https://github.com/macro-inc/macro/pull/10736), merged 2026-11-13.

## Symptom

Email search could show the inbox tutorial and Load More while the query was too short or still debouncing. A filtered-out result page could also leave no rows and a Load More button.

## Root cause

`EmailList` still used inbox tutorial and paging state during search. Automatic continuation was restricted to searches that needed membership checks.

## Fix

`EmailList.tsx` uses search state for tutorials and paging, and `EmailEmptyState.tsx` distinguishes short and pending queries. `use-email-query.ts` automatically advances empty filtered pages until it can display a result or runs out of pages.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-view/queries/use-email-query.test.ts` covers search paging behavior.

## Prior art

None found.
