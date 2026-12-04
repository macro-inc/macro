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
source: backfilled
---

# fix(agents): center narrow result cards in agent sessions

[#12588](https://github.com/macro-inc/macro/pull/12588), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Cards an agent displays in a session (lists, agendas, tags, item cards, bot tokens) are narrower than the transcript and sat against its left edge, leaving an empty band on the right.

## Fix

- `DisplayResultsToolCall` wraps the view in a container that centers agent cards (`data-agent-card`) and the narrow view blocks (`data-view-card`: the cards group and bot token card) with auto margins.
- Item cards inside a cards group are excluded, so they stay under the group's title.
- Other hosts of the same views (presented views in channels and DMs) are unchanged.

Card in an 900px transcript column, before → after: left/right gap 0/324px → 162/162px.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
