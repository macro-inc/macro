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
source: backfilled
---

# fix(graphql-soup): gate cache sessions and defer draft recovery

[#7923](https://github.com/macro-inc/macro/pull/7923), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Signed-out pages could initialize the GraphQL cache, live subscriptions, and
draft recovery before an account was available. Draft admission could then
roll back saved intent. After session expiry, removing observed queries also
left long-lived auth observers attached to obsolete query objects, preventing
same-tab sign-in from activating the cache for the next account.

## Fix

- Gate the cached and realtime GraphQL clients on the tab's signed-in session.
  Activate them reactively on sign-in and dispose them after the logout wipe.
- Defer draft admission until authenticated user info is available, preserving
  queued intent while allowing unrelated mutations to drain.
- Stop polling retired cache hosts and report recovery failures once per cause.
- Rebind observed queries to fresh empty queries during an account wipe, without
  fetching during cleanup. Clear initial and placeholder data so neither a later
  reset nor keepPreviousData can restore the previous account's rows; preserve
  observer updates and periodic refetches. Remove unobserved queries.
- Cover session activation, teardown, observer rebinding, and draft deferral
  with regression tests; seed the signed-in marker in the browser fixture.
- Document same-tab session-expiry and account-switch verification in the login
  agent guide.

[Signed-out signup page](https://cursor.com/agents/bc-640d1766-5bad-57e6-a679-ed0b66a63059/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fplaywright-signed-out-signup.png)

[Live update arriving in the first tab without reload](https://cursor.com/agents/bc-640d1766-5bad-57e6-a679-ed0b66a63059/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fplaywright-live-update-tab-a.png)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/auth/logout.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/queries/email/local-drafts.test.ts`
- `apps/web/src/lib/queries/persistence.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`
- `apps/web/tests/functional/optimistic-mutations.spec.ts`

## Prior art

_not recorded_
