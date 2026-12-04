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
source: enriched
---

# fix(routines): open a shared routine template when the routine itself is not readable

[#10623](https://github.com/macro-inc/macro/pull/10623), merged 2026-11-22.

## Symptom

A non-owner could see a shared routine mention as No Access and get Unable to load routine when opening its template.

## Root cause

The owner-only routine read failed before the detail page or preview could choose the shared template fallback.

## Fix

The detail page uses the template on a refused owner read and skips retrying that refusal. The routine mention fetcher also tries the template read.

## How it was found

A two-account local reproduction showed both errors for the recipient of a shared routine.

## Prevention

`apps/web/src/features/routines/routine-detail.test.tsx` and `apps/web/src/lib/queries/preview/tests/routine-fetcher.test.ts` cover refused reads, refetches, and owner behavior.

## Prior art

- [#9223](https://github.com/macro-inc/macro/pull/9223): Introduced routine sharing from the Share menu and mentions.
