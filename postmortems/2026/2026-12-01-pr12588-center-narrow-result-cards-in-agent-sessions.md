---
pr: 12588
title: "fix(agents): center narrow result cards in agent sessions"
date: 2026-12-01
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/parts/DisplayResultsToolCall.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/BotCredential.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/Cards.tsx"
severity: user-facing
source: enriched
---

# fix(agents): center narrow result cards in agent sessions

[#12588](https://github.com/macro-inc/macro/pull/12588), merged 2026-12-01.

## Symptom

Narrow agent result cards sat at the left edge of a wider transcript, leaving empty space to the right.

## Root cause

`DisplayResultsToolCall.tsx` rendered the view without centering the narrow card elements.

## Fix

The transcript wrapper gives agent cards and marked narrow views automatic horizontal margins. It leaves cards inside a group aligned with the group's title.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
