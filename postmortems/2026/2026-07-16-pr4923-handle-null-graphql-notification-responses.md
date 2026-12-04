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
source: backfilled
---

# fix(soup): handle null GraphQL notification responses

[#4923](https://github.com/macro-inc/macro/pull/4923), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR adds better error handling the the frontend if there are gql errors in the response, and updates the notification loader edge to discard entity types its not aware of, instead of being a hard error

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/solid/create-query-signal.test.ts`

## Prior art

_not recorded_
