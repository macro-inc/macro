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
source: enriched
---

# fix(soup): keep long filters under the server's depth limit

[#8739](https://github.com/macro-inc/macro/pull/8739), merged 2026-10-24.

## Symptom

The Channels Threads rail could fail with a GraphQL filter depth error for users with many distinct conversations.

## Root cause

`queries/soup/graphql/ast.ts` compiled long AND or OR clause lists into one-sided trees, exceeding the server's 64-level cap.

## Fix

Collect operands that share a logical operator, and balance chains that would exceed the depth budget. Preserve the order and meaning of the clauses.

## How it was found

GraphQL logs recorded filter depth exceeding 64, mostly on the Channels surface.

## Prevention

`queries/soup/graphql/ast.test.ts` checks depth for long clause chains and preservation of short filter shapes.

## Prior art

None found.
