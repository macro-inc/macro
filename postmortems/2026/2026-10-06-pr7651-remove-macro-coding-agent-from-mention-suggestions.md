---
pr: 7651
title: "fix(agents): remove Macro Coding Agent from mention suggestions"
date: 2026-10-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/macroAi.ts"
  - "apps/web/src/features/channel/use-agent-mention-users.test.ts"
  - "apps/web/src/features/channel/use-agent-mention-users.ts"
  - "apps/web/src/features/channel/use-chat-v3-agents-flag.ts"
  - "apps/web/src/features/property/queries/agent-assignees.test.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: enriched
---

# fix(agents): remove Macro Coding Agent from mention suggestions

[#7651](https://github.com/macro-inc/macro/pull/7651), merged 2026-10-06.

## Symptom

The removed coding agent still appeared in mention suggestions and could launch a session.

## Root cause

The shared mention path added a synthetic entry and could retain entries from the existing bot or participant list.

## Fix

Remove the synthetic suggestion and filter both forms of the coding agent ID from mention results and task assignee choices. Apply the filters across rollout states.

## How it was found

_not recorded_

## Prevention

Added rollout and stale-entry coverage in `channel/use-agent-mention-users.test.ts` and `property/queries/agent-assignees.test.ts`.

## Prior art

None found.
