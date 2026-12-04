---
pr: 6255
title: "fix: new app views feature flag ready wait causing infinite loading"
date: 2026-09-08
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
severity: user-facing
source: enriched
---

# fix: new app views feature flag ready wait causing infinite loading

[#6255](https://github.com/macro-inc/macro/pull/6255), merged 2026-09-08.

## Symptom

The app could keep showing a loading block while waiting for the new-views feature flag.

## Root cause

The legacy-or-new registry in `componentRegistry.tsx` waited for flag readiness without a deadline.

## Fix

The registry treats the flag as ready after five seconds. If the flag is still unavailable, it can render the legacy views.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
