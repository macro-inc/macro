---
pr: 7584
title: "fix(agents): preserve sessions through navigation handoff"
date: 2026-10-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/block-agent/agent-session-provider.tsx"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/features/block-agent/context/pending-session.test.tsx"
  - "apps/web/src/features/block-agent/context/pending-session.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/features/block-agent/context/resolve-session-id.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): preserve sessions through navigation handoff

[#7584](https://github.com/macro-inc/macro/pull/7584), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fast session creation and prompt acceptance could finish before the destination view mounted. The temporary caller then released the last `AgentSession` reference, destroying its fold and ending the prompt trace; the destination opened a new instance. In a local warm-start trace, acceptance/release occurred at 180 ms while navigation mounted at 223 ms.

Hold a separate navigation reference until the shared provider acquires the destination session. Keep the prompt operation's reference independent, and bound abandoned registry entries to five minutes with immediate failure cleanup. Both destination variants use the same explicit handoff.

Validation: 38 focused tests exercise the real `AgentSession`, both POST/mount orders, failed delivery, unmount during POST, expiry, and late creation. Full web TypeScript passed with a 16GB heap; `just check` and diff checks passed. Chromium warm-start validation now keeps the original prompt trace through readable DOM and paint instead of ending it as released during navigation. All five independent reviews passed. Updated the AI app guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/pending-session.test.tsx`
- `apps/web/src/features/block-agent/context/resolve-session-id.test.ts`

## Prior art

_not recorded_
