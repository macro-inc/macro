---
pr: 7697
title: "fix(soup): keep GraphQL Soup lists when a page lacks its soup payload"
date: 2026-10-07
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
severity: user-facing
source: enriched
---

# fix(soup): keep GraphQL Soup lists when a page lacks its soup payload

[#7697](https://github.com/macro-inc/macro/pull/7697), merged 2026-10-07.

## Symptom

The Chat Threads rail showed Couldn't load conversations when an infinite-query page omitted its Soup payload.

## Root cause

`createGraphqlSoupAstItemsQuery` assumed every page's user object contained `soup.items`. That dereference threw during selection and failed the whole query.

## Fix

Filter incomplete pages before mapping items and records. Stop cursor progression for a page without Soup data while keeping the complete pages visible.

## How it was found

Frontend logs showed a repeated undefined-items error while the tab loaded.

## Prevention

Added missing-payload coverage in `lib/queries/soup/graphql/items.test.ts`.

## Prior art

None found.
