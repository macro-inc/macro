---
pr: 777
title: "fix: add unauthed retry to legacy api rpc client"
date: 2026-01-05
area: "repo"
crates: []
paths:
  - "js/app/packages/service-clients/service-gql/client.ts"
severity: user-facing
source: enriched
---

# fix: add unauthed retry to legacy api rpc client

[#777](https://github.com/macro-inc/macro/pull/777), merged 2026-01-05.

## Symptom

A 401 from the legacy permissions RPC could fail the frontend request.

## Root cause

`service-gql/client.ts` initialized headers with the RPC client and made permission requests without retrying authorization failures.

## Fix

Added `withRetryOn401` around legacy permission calls. It clears cached headers and applies increasing delays before retrying errors reported as 401, up to three retries.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
