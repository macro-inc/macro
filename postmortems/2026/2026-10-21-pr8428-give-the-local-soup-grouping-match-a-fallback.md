---
pr: 8428
title: "fix(web): give the local soup grouping match a fallback"
date: 2026-10-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/grouped-local-projection.ts"
severity: user-facing
source: enriched
---

# fix(web): give the local soup grouping match a fallback

[#8428](https://github.com/macro-inc/macro/pull/8428), merged 2026-10-21.

## Symptom

The FE-35 query code check rejected the Soup grouping matcher.

## Root cause

In `grouped-local-projection.ts`, `localSoupGroupKeys` used bare `.exhaustive()`, which throws when a newer server introduces an unknown grouping field.

## Fix

The matcher returns undefined for an unknown field. The projection then keeps the grouping key supplied by the server.

## How it was found

The ast-grep rule reported the bare matcher.

## Prevention

No new regression test added.

## Prior art

None found.
