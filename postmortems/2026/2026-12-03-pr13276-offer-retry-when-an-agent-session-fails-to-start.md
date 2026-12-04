---
pr: 13276
title: "fix(desktop): offer Retry when an agent session fails to start"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.test.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): offer Retry when an agent session fails to start

[#13276](https://github.com/macro-inc/macro/pull/13276), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-66: Sending a Home prompt while the API is unreachable opens a dead-end 'Unable to start this agent' page with no Retry

## Fix

A failed session create left the session page with only the error, since nothing could run the create again. The pending session can now re-run its create with the same id and first prompt, and both session pages show Retry while the create itself is what failed.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-66/evidence/after-native.out`: the same page shows Retry, and clicking it sends `POST /agent-harness/agent-sessions` again (it fails again because the API is still offline); `/home/eric/state/factories/desktop-factory/log/fixes/df-66/evidence/after-unit.log`: 20/20 pass, including a retry that creates the same session with the same first prompt and opens it, and no Retry once the session exists and only its first prompt failed
- **Checks:** `just check`, `bun run type-check`, `bun run test src/features/block-agent src/features/agents-view` (885 passed)

## Prior art

_not recorded_
