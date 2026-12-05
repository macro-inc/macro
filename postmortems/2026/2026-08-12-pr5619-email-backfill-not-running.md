---
pr: 5619
title: "fix(graphql): email backfill not running"
date: 2026-08-12
area: "graphql"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql"
severity: user-facing
source: enriched
---

# fix(graphql): email backfill not running

[#5619](https://github.com/macro-inc/macro/pull/5619), merged 2026-08-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`apps/web/src/lib/service-clients/service-storage/graphql/soup.graphql` removes the `latestContentMessage` selection from `SoupItemFields`. The query no longer requests that nested email message payload.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
