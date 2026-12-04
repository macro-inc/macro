---
pr: 10623
title: "fix(routines): open a shared routine template when the routine itself is not readable"
date: 2026-11-22
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/routines/context/routine-sources.ts"
  - "apps/web/src/features/routines/queries/routine-sources.ts"
  - "apps/web/src/features/routines/queries/routines.ts"
  - "apps/web/src/features/routines/routine-detail.test.tsx"
  - "apps/web/src/features/routines/routine-detail.tsx"
  - "apps/web/src/lib/queries/preview/fetchers.ts"
  - "apps/web/src/lib/queries/preview/tests/routine-fetcher.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(routines): open a shared routine template when the routine itself is not readable

[#10623](https://github.com/macro-inc/macro/pull/10623), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

People who aren't a routine's owner see a shared routine's mention as `No Access`, and its template card's View template button opens "Unable to load routine" instead of the template.

## Fix

The routine page shows the shared template when the server refuses the routine read (401/403/404), and doesn't retry that refusal. A routine mention's preview falls back to the template's read, and the owner's view and load errors stay as they were.

## How it was found

_not recorded_

## Prevention

- Unit tests: `routine-detail.test.tsx` covers a refused read (UNAUTHORIZED, NOT_FOUND) showing the template, the template staying through a refetch, and a routine in the viewer's own list keeping the owner view. `routine-fetcher.test.ts` covers the template fallback for a mention preview.
- The same local repro on this branch: the member sees the mention as `Weekly digest`, View template and clicking the mention both open the template, and the owner still gets the editor (`after-*` screenshots).
- Not covered: an owner opening a link to a routine they deleted gets a 404 and lands on the template page's "isn't shared as a template" message, because the client can't tell that 404 from a non-owner's.

## Prior art

_not recorded_
