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
source: backfilled
---

# fix(email): show a search state, not the tutorial row and Load More

[#10736](https://github.com/macro-inc/macro/pull/10736), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email search under 3 characters (the search service's minimum), or still debouncing, listed no rows but kept offering the inbox list's own next page, so Signal showed the Watch tutorial row over a lone Load More button and All mail and Archived showed just the button. While the search field has text the list now shows only search states: no tutorial row, the loading spinner while the search runs, "Keep typing to search" for a short query (the wording channel call search uses), and Load More only for further result pages.

A page of hits that the tab drops on the client (Archived keeps only archived hits) could also leave Load More over no rows; those searches now page on by themselves until a row shows or results run out, which alias and saved-view search already did.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/use-email-query.test.ts`

## Prior art

_not recorded_
