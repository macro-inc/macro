---
pr: 6375
title: "fix: remove composer feature flag"
date: 2026-09-14
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix: remove composer feature flag

[#6375](https://github.com/macro-inc/macro/pull/6375), merged 2026-09-14.

## Symptom

The Create Agent entry point could use the direct creation path independently of the chat-v3 agents flag.

## Root cause

The launcher checked a dedicated `enableAgentSessionComposer` flag to decide whether to open the composer.

## Fix

Check `enableChatV3Agents` in `Launcher.tsx` for the session composer. Remove the separate flag from `featureFlags.ts` and update the agent guide.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
