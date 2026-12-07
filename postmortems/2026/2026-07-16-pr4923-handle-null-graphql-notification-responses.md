---
pr: 4923
title: "fix(soup): handle null GraphQL notification responses"
date: 2026-07-16
area: "soup"
crates:
  - "graphql_notification"
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/solid/create-query-signal.test.ts"
  - "apps/web/src/lib/graphql-cache/solid/create-query-signal.ts"
  - "apps/web/src/lib/queries/soup/reactive-items.ts"
  - "crates/graphql_notification/src/loaders.rs"
  - "crates/graphql_notification/src/loaders/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): handle null GraphQL notification responses

[#4923](https://github.com/macro-inc/macro/pull/4923), merged 2026-07-16.

## Symptom

Soup could fail to display when GraphQL returned null data with notification errors.

## Root cause

The query signal replaced valid data with a null payload, and the notification loader treated unrecognized entity types as hard errors.

## Fix

Retain the last non-null query result in `create-query-signal.ts`, expose and log Soup query errors, and skip unrecognized types in `graphql_notification/src/loaders.rs`.

## How it was found

_not recorded_

## Prevention

Add a null-data retention test in `create-query-signal.test.ts` and loader coverage in `graphql_notification/src/loaders/test.rs`.

## Prior art

None found.
