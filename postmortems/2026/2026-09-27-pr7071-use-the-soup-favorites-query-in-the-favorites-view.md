---
pr: 7071
title: "fix(email): use the Soup favorites query in the Favorites view"
date: 2026-09-27
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-query.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(email): use the Soup favorites query in the Favorites view

[#7071](https://github.com/macro-inc/macro/pull/7071), merged 2026-09-27.

## Symptom

Unfavoriting an email could send the Favorites view through an empty loading state.

## Root cause

`buildEmailQuery` rebuilt an ID-based filter when favorite membership changed, altering the query key. Browsing also waited for separate favorite metadata.

## Fix

`email-query.ts` uses Soup's stable favorites filter for browsing, with ID scope reserved for text search. `use-email-query.ts` no longer waits for separate favorite membership before showing the list.

## How it was found

_not recorded_

## Prevention

`email-query.test.ts` and `use-email-query.test.ts` cover stable query arguments, pending or failed favorite metadata, optimistic removal, and rollback.

## Prior art

- [#7070](https://github.com/macro-inc/macro/pull/7070): The underlying change this Favorites fix was stacked on.
