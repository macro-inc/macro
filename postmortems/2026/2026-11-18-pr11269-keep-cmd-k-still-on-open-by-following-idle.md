---
pr: 11269
title: "fix(search): keep Cmd+K still on open by following idle history changes once a minute"
date: 2026-11-18
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.test.ts"
  - "apps/web/src/lib/queries/subscribe-to-visible-cache-changes.ts"
  - "apps/web/src/lib/queries/visible-refresh.test.ts"
  - "apps/web/src/lib/queries/visible-refresh.ts"
severity: user-facing
source: enriched
---

# fix(search): keep Cmd+K still on open by following idle history changes once a minute

[#11269](https://github.com/macro-inc/macro/pull/11269), merged 2026-11-18.

## Symptom

Opening Command K could move the rows after first paint and delay the first typed search.

## Root cause

Quick Access stopped refreshing history and recent channels while idle, then did a catch-up read when a list opened.

## Fix

Follow cache changes promptly while a list is active and at most once a minute otherwise. Use `intervalWhileRead` so opening the list does not trigger a catch-up read.

## How it was found

_not recorded_

## Prevention

Updated refresh cadence coverage in `QuickAccessSource.test.ts` and `subscribe-to-visible-cache-changes.test.ts`.

## Prior art

- [#11222](https://github.com/macro-inc/macro/pull/11222): Added the idle pause and catch-up behavior.
