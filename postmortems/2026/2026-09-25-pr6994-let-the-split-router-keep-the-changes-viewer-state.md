---
pr: 6994
title: "fix(agent-changes): let the split router keep the changes viewer state"
date: 2026-09-25
area: "agent-changes"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-routes.ts"
  - "apps/web/src/components/app/split-layout/tests/app-route-search.test.ts"
  - "apps/web/src/features/agent-changes/core/url-state.ts"
  - "apps/web/src/features/agent-changes/url-diff-state.ts"
severity: user-facing
source: enriched
---

# fix(agent-changes): let the split router keep the changes viewer state

[#6994](https://github.com/macro-inc/macro/pull/6994), merged 2026-09-25.

## Symptom

Clicking Changes in an agent session did not open the pane, and incoming Changes links lost their layout.

## Root cause

`createUrlDiffState` stored pane state in the bare `diff` key, which `encodeSplitRouterLocation` dropped because the route manifest did not own it.

## Fix

`url-state.ts` exports `DIFF_SEARCH_PARAM`, which the reader and writer share. `app-routes.ts` declares it globally so the split router retains all hosts' entries across commits.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/split-layout/tests/app-route-search.test.ts` checks round-tripping Changes state and dropping genuinely unowned keys.

## Prior art

- [#6728](https://github.com/macro-inc/macro/pull/6728): Introduced the standalone split router and its search key ownership rules.
