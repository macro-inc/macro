---
pr: 8739
title: "fix(soup): keep long filters under the server's depth limit"
date: 2026-10-24
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/ast.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.ts"
severity: user-facing
source: backfilled
---

# fix(soup): keep long filters under the server's depth limit

[#8739](https://github.com/macro-inc/macro/pull/8739), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

Production keeps logging `[GraphQL] depth exceeds 64` from the `Soup` query: 8 users in the last two weeks, 19 errors on Oct 23 alone. Most of them were on `/app/channels`. The server rejects a `filters` value nested deeper than 64 JSON levels (`graphql_soup_filter_input::MAX_FILTER_DEPTH`). The client builds clause lists as one-sided chains, and each `and`/`or` adds two levels. So about 32 clauses are enough to fail.

The Channels **Threads** rail hits this first. It pages through up to 500 of the user's threads, collects their distinct conversations, and loads those channels by id with one `include: { channelId: [...] }` filter. Anyone with threads in 32 or more conversations sees "Couldn't load conversations." in that rail. Every later write also re-runs the query through the notification refresh (`revalidateNotificationReaders`), which is where `Failed to reconcile notification state` comes from.

## Fix

`compileExprWithLeaf` (`lib/queries/soup/graphql/ast.ts`), the step that turns every Soup AST into GraphQL filter input, now checks the compiled depth. If an expression is deeper than 62 levels (64, minus the two levels `filters` can wrap it in), it regroups each run of one operator (`&` or `|`) into a balanced tree and compiles again. Operand order is kept. A balanced tree grows by about 2·log₂ n levels instead of 2n, so 500 channel ids compile to depth 20.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/soup/graphql/ast.test.ts`

## Prior art

_not recorded_
