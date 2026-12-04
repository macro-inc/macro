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
source: backfilled
---

# fix(agents): show live viewers in session headers

[#9003](https://github.com/macro-inc/macro/pull/9003), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Agent session headers did not show who else was viewing the session.

MACRO-01a08c28-fe85-7df3-8e99-c4ee28ccaee8

## Fix

- Add the shared live viewer avatars to the agent split header, inside a touch header island on phones and tablets.
- Let `BlockLiveIndicators` receive a reactive entity ID so sessions created through a placeholder show presence for the resolved session and can render outside legacy block context. Existing block callers keep their default behavior.
- Reuse `AgentSessionProvider`'s existing `agent_session` subscription. Gateway tracking already accepts that entity type, so no backend change is needed.
- Keep the shared self-exclusion, three-avatar limit, overflow count, and feature flag. Document the identity requirement and viewer walkthrough.
- Before/after images below use an isolated browser fixture with the real header, subscription client, and presence store. Account services, user icon data, and gateway transport are fixtures; signed-in hosted-dev verification remains unavailable without two authenticated accounts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
