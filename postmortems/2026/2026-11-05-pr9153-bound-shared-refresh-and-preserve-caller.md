---
pr: 9153
title: "fix(auth): bound shared refresh and preserve caller cancellation"
date: 2026-11-05
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/auth/session-refresh.ts"
  - "apps/web/src/lib/core/util/fetchWithToken-tracing.test.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.spec.ts"
  - "apps/web/src/lib/core/util/fetchWithToken.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: enriched
---

# fix(auth): bound shared refresh and preserve caller cancellation

[#9153](https://github.com/macro-inc/macro/pull/9153), merged 2026-11-05.

## Symptom

On iOS after resume, a pending refresh could stall requests retrying after HTTP 401 and
prevent socket setup until relaunch.

## Root cause

Both callers waited on one unbounded refresh promise. The GraphQL path also returned the
original HTTP 401 after a transient refresh failure.

## Fix

`apps/web/src/lib/core/auth/session-refresh.ts` bounds refresh to 12 seconds or loss of
the native network path and lets each caller cancel its own wait. `fetchWithToken.ts`
passes caller cancellation, and `graphql-soup.ts` preserves transient failure as
retryable.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/fetchWithToken.spec.ts` covers refresh setup and recovery,
and `fetchWithToken-tracing.test.ts` updates trace assertions.
`apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts` covers the
GraphQL refresh result.

## Prior art

None found.
