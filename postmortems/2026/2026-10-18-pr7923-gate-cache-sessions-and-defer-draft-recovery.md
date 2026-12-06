---
pr: 7923
title: "fix(graphql-soup): gate cache sessions and defer draft recovery"
date: 2026-10-18
area: "graphql-soup"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/auth/logout.test.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/persistence.test.ts"
  - "apps/web/src/lib/queries/persistence.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/routes/Root.tsx"
  - "apps/web/tests/functional/optimistic-mutations.spec.ts"
  - "docs/agent-guide/login.md"
severity: user-facing
source: enriched
---

# fix(graphql-soup): gate cache sessions and defer draft recovery

[#7923](https://github.com/macro-inc/macro/pull/7923), merged 2026-10-18.

## Symptom

Signed-out tabs could roll back queued draft intent, and signing in again in the same tab could fail to reactivate the GraphQL cache.

## Root cause

The GraphQL clients and queue could start before the account was known. Account cleanup removed observed queries and left auth subscribers attached to obsolete query objects.

## Fix

The web app gates cached and realtime clients on the signed-in session. `local-drafts.ts` defers admission until account info is ready, and `persistence.ts` rebinds observers to clean queries during teardown.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/email/local-drafts.test.ts`, `apps/web/src/lib/queries/persistence.test.ts`, and `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts` cover deferred admission, observer rebinding, and cache session changes.

## Prior art

- [#7397](https://github.com/macro-inc/macro/pull/7397): Earlier queue fix to keep email mutations from blocking unrelated work.
