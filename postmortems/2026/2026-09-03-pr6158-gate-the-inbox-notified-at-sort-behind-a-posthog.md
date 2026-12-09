---
pr: 6158
title: "fix(web): gate the inbox notified_at sort behind a PostHog flag"
date: 2026-09-03
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/inbox-view/queries/inbox-query.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-results.test.ts"
  - "apps/web/src/features/inbox-view/queries/inbox-results.ts"
  - "apps/web/src/features/inbox-view/queries/use-inbox-query.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(web): gate the inbox notified_at sort behind a PostHog flag

[#6158](https://github.com/macro-inc/macro/pull/6158), merged 2026-09-03.

## Symptom

Signal and Noise inbox tabs always used notification-based ordering.

## Root cause

The inbox query and grouping code applied notification timestamps by tab alone.

## Fix

Add a notified-sort capability controlled by a feature flag in `use-inbox-query.ts`. Use it for query sort selection and date buckets, and gate the legacy unified-list presets in `soup-view-context.tsx`.

## How it was found

_not recorded_

## Prevention

`inbox-view/queries/inbox-results.test.ts` verifies that disabling the capability restores recency ordering.

## Prior art

None found.
