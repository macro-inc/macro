---
pr: 7499
title: "fix(web): preserve cached tasks offline and unblock startup"
date: 2026-10-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/soup/graphql/grouped-items-offline.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.ts"
  - "apps/web/src/lib/queries/soup/quick-access-pending.test.tsx"
  - "apps/web/src/lib/queries/soup/quick-access-skills.ts"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: backfilled
---

# fix(web): preserve cached tasks offline and unblock startup

[#7499](https://github.com/macro-inc/macro/pull/7499), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Keep current-query grouped Tasks data visible when a background refresh fails at the transport layer, including cached empty results.
- Track the selected query input so retained rows from previous filters cannot hide a new-query failure. Continue surfacing HTTP/GraphQL errors and initial cache misses.
- Gate Quick Access skills data reads with `queryReadyGate` so pending, disabled, or paused discovery queries cannot suspend the app shell.
- Add regression coverage and update the Tasks/navigation agent guides.

## How it was found

_not recorded_

## Prevention

- Regression tests reproduced both bugs before the fixes.
- **99 tests passed** across the affected Soup, Quick Access, grouped-query, and Tasks suites.
- **`just check` passed.**
- Chromium against the local frontend and hosted dev backend:
  - navigation stays visible while skills discovery is held pending;
  - previously cached Priority-grouped Tasks remain readable after navigating away and returning offline;
  - an injected GraphQL access-denied error still displays the error screen.
- Full TypeScript checking was attempted with an 8 GiB Node heap. It remains blocked by 10 unrelated missing exports/model members from `@ironcalc/wasm` in `packages/spreadsheet`; no errors were reported in changed files.

## Prior art

_not recorded_
