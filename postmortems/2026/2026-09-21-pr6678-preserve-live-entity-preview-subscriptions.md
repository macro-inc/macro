---
pr: 6678
title: "fix(activity): preserve live entity preview subscriptions"
date: 2026-09-21
area: "activity"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(activity): preserve live entity preview subscriptions

[#6678](https://github.com/macro-inc/macro/pull/6678), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening Activity with GraphQL previews enabled could enter a synchronous subscription/rebatch loop and freeze the page. Keep preview and channel-name subscription ownership separate from reactive value reads, and prevent eager TanStack fallback setup from tracking preview results in the subscription-owning memo.

The regression exercises the real preview batcher and disabled TanStack query, with a bounded failure so the test cannot hang. Validation: 242 focused tests, frontend TypeScript, `just check`, and all five QC reviewers passed. Verified and recorded in the shared `--with-chrome` browser: initial Activity rendering, populated entity names and overview, reload, scrolling, and no JavaScript exceptions. The proof video is retained separately at `target/activity-pr-proof/6678-crash-fix.mp4` in the shared workspace, outside this PR’s diff.

Stack foundation: merge this first, then #5674, then #5675.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/hooks/usePropertyEntityDisplay.test.tsx`

## Prior art

_not recorded_
