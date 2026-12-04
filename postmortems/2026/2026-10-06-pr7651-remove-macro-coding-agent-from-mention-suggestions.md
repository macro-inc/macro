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
source: backfilled
---

# fix(agents): remove Macro Coding Agent from mention suggestions

[#7651](https://github.com/macro-inc/macro/pull/7651), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Macro Coding Agent remained available in the shared mention menu after it was removed from the agent picker, allowing mentions to launch Daytona sessions. Remove its synthetic suggestion and filter its bare and principal IDs from existing participant/bot entries regardless of rollout state. The shared task agent selector also excludes it.

Update the mention documentation and regression coverage for rollout states, stale entries, and disabled agent suggestions.

Validation:
- 33 tests passed across mention users, task agent assignees, and composer input slots.
- `nix develop --command just check` passed.
- Browser verification blocked: this checkout has no saved login or refresh token.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/use-agent-mention-users.test.ts`
- `apps/web/src/features/property/queries/agent-assignees.test.ts`

## Prior art

_not recorded_
