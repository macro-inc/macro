---
pr: 6060
title: "fix(web): handle async-graphql legacy projection errors"
date: 2026-08-31
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(web): handle async-graphql legacy projection errors

[#6060](https://github.com/macro-inc/macro/pull/6060), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR improves the error handling for gql errors so they are identified correctly, we also make sure to strip the client only a teammate directive for the subscription transport as well.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
