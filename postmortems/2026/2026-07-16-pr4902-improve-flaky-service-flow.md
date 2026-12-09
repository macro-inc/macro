---
pr: 4902
title: "fix(mobile): improve flaky service flow"
date: 2026-07-16
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/core/util/result.ts"
  - "apps/web/src/routes/Root.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): improve flaky service flow

[#4902](https://github.com/macro-inc/macro/pull/4902), merged 2026-07-16.

## Symptom

Startup could handle a temporary user-info failure the same way as an expired login.

## Root cause

`apps/web/src/routes/Root.tsx` branched on the user-info query error without distinguishing unauthorized from retryable failures.

## Fix

`Root.tsx` uses `thrownResultErrorHasCode` to redirect unauthorized sessions and adds a dedicated offline fallback route. `apps/web/src/lib/core/auth/logout.ts` shares local session cleanup between logout and the expired-session flow.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
