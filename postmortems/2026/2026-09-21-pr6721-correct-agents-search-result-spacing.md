---
pr: 6721
title: "fix(web): correct agents search result spacing"
date: 2026-09-21
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: enriched
---

# fix(web): correct agents search result spacing

[#6721](https://github.com/macro-inc/macro/pull/6721), merged 2026-09-21.

## Symptom

With only a few matches, Agents conversation search results were spaced apart instead of staying grouped at the top.

## Root cause

The conversation context menu wrapper could participate in the list's flex sizing.

## Fix

Give `ConversationContextMenu` explicit auto height and prevent flex shrinking in `apps/web/src/features/agents-view/components/AgentsSidebar.tsx`. Search results retain compact row spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
