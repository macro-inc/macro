---
pr: 7263
title: "fix(home): exclude noise emails from recent activity"
date: 2026-09-30
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/home/queries/home-results.test.ts"
  - "apps/web/src/features/home/queries/home-results.ts"
  - "apps/web/src/features/home/queries/use-home-query.test.ts"
  - "apps/web/src/lib/queries/soup/transform-utils.test.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(home): exclude noise emails from recent activity

[#7263](https://github.com/macro-inc/macro/pull/7263), merged 2026-09-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Desktop Home merges Signal inbox results with recent activity. The recent-activity source is unfiltered, so recently touched Noise emails could appear in Home even though the inbox query correctly excluded them.

Require the server's `isSignal === true` classification before admitting recent emails into Home, including the shared merge used by local search. Preserve other recent activity and pagination through pages containing only Noise. Add the existing wire field to `EmailEntity`, regression coverage, and browser verification guidance.

The unfiltered activity merge was introduced in #6419. Recent rollout/navigation changes may have exposed it more broadly; this change does not assume a particular rollout caused the report.

Validation:
- New regression tests failed before the fix with Noise, Noise drafts, and unclassified emails in Home.
- `bun run test src/features/home/queries src/lib/queries/soup/transform-utils.test.ts`: 79 tests passed across 7 files.
- `just check` and `git diff --check` passed.
- Browser verification was blocked by browser runtime setup failing on a disallowed `node:process` import.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/queries/home-results.test.ts`
- `apps/web/src/features/home/queries/use-home-query.test.ts`
- `apps/web/src/lib/queries/soup/transform-utils.test.ts`

## Prior art

_not recorded_
