---
pr: 9003
title: "fix(agents): show live viewers in session headers"
date: 2026-10-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/component/AgentSplitHeader.tsx"
  - "apps/web/src/lib/core/component/LiveIndicators.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): show live viewers in session headers

[#9003](https://github.com/macro-inc/macro/pull/9003), merged 2026-10-28.

## Symptom

Agent session headers did not show other live viewers.

## Root cause

The agent split header did not mount the shared presence indicator, which defaulted to the legacy block identity.

## Fix

Pass the resolved session ID to `BlockLiveIndicators` from `AgentSplitHeader.tsx`, including the touch header. Reuse the agent session's existing presence subscription.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
