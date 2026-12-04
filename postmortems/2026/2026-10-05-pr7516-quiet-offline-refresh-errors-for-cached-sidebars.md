---
pr: 7516
title: "fix(web): quiet offline refresh errors for cached sidebars"
date: 2026-10-05
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/queries/project-soup.test.ts"
  - "apps/web/src/features/projects/queries/project-soup.ts"
  - "apps/web/src/features/projects/views/projects-sidebar.test.tsx"
  - "apps/web/src/features/projects/views/projects-sidebar.tsx"
  - "apps/web/src/lib/core/util/request-error.test.ts"
  - "apps/web/src/lib/core/util/request-error.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/tasks.md"
severity: user-facing
source: backfilled
---

# fix(web): quiet offline refresh errors for cached sidebars

[#7516](https://github.com/macro-inc/macro/pull/7516), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #7499: keep cached Chat and My projects lists usable without misleading refresh-error messages.

- Treat a current-query, current-generation cached Soup response as usable before local reconciliation finishes, preventing a failed refresh from warning alongside cached channel/DM rows.
- Suppress response-free network refresh errors for cached project collections, including cached empty results.
- Preserve the caught error type and action in My projects so a manual refresh rejection does not reintroduce an already-suppressed warning.
- Add a narrow response-free network-error classifier; preserve HTTP/GraphQL failures, unknown application errors, cache misses, changed-filter/cache-generation failures, and failed continuation loads.
- Keep refresh promises rejecting and background retries running. Update the Chat/Tasks agent guides.

## How it was found

_not recorded_

## Prevention

- Added regression cases that failed before the fixes.
- **362 tests passed across 43 affected files**, rerun after rebasing onto current `main`.
- **`just check` passed** (existing warn-only findings remain).
- Browser verification against the local frontend and hosted dev backend:
  - cached Chat rows remain visible without warnings alongside populated sections after refresh transport failures;
  - My projects retains its cached links quietly in actual browser Offline mode;
  - an injected HTTP 503 still shows a warning with cached project links;
  - a manual retry that then fails at the transport layer clears that warning without removing the cached links;
  - GraphQL forbidden errors still appear.
- Full TypeScript checking with an 8 GiB heap remains blocked by 10 unrelated missing exports/model members in `@ironcalc/wasm` used by `packages/spreadsheet`; no errors reported in changed files.

## Prior art

_not recorded_
