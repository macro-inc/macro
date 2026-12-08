---
pr: 11279
title: "fix(email): read on past empty search pages after Load More"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/queries/advance-empty-alias-pages.test.ts"
  - "apps/web/src/features/email-view/queries/advance-empty-alias-pages.ts"
  - "apps/web/src/features/email-view/queries/advance-empty-pages.test.ts"
  - "apps/web/src/features/email-view/queries/advance-empty-pages.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/email-view/queries/use-reminder-email-source.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): read on past empty search pages after Load More

[#11279](https://github.com/macro-inc/macro/pull/11279), merged 2026-11-18.

## Symptom

Load More in email search could add no visible rows even when later pages contained matches.

## Root cause

Manual pagination stopped after one page, while server and local filters could eliminate every candidate on that page.

## Fix

The query uses `advance-empty-pages.ts` to continue through empty pages until rows arrive, the query changes, or another stopping condition is met. It bounds initial and manual loads to five pages per action.

## How it was found

_not recorded_

## Prevention

`advance-empty-pages.test.ts` covers empty-page advancement and its request bound.

## Prior art

- [#11050](https://github.com/macro-inc/macro/pull/11050): Applied email state filtering before paginating, which can yield empty pages.
