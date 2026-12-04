---
pr: 10385
title: "fix(agent-navigation): open each item once in one tab, with a safe Undo"
date: 2026-11-12
area: "agent-navigation"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agent-navigation/primitives/apply-ui-command.test.tsx"
  - "apps/web/src/features/agent-navigation/primitives/apply-ui-command.ts"
  - "apps/web/src/features/agent-navigation/primitives/arrival-motion.ts"
  - "apps/web/src/features/agent-navigation/views/agent-navigation.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/agent-session/ui-client.test.ts"
  - "apps/web/src/lib/core/agent-session/ui-client.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agent-navigation): open each item once in one tab, with a safe Undo

[#10385](https://github.com/macro-inc/macro/pull/10385), merged 2026-11-12.

## Symptom

Agent navigation could duplicate an already visible item or open it in two copied tabs. Undo could mark the item read or leave a guarded pane invisible.

## Root cause

The room check preceded visible-route matching, copied tabs shared a session-storage ID, and Undo released the read hold before verifying that departure removed the pane.

## Fix

`apply-ui-command.ts` checks visible routes before capacity and holds reads until Undo settles. `arrival-motion.ts` can reverse the departure if a pane stays, and `ui-client.ts` reconciles duplicate live tab IDs over BroadcastChannel.

## How it was found

These cases remained open in review of #10136.

## Prevention

`apps/web/src/features/agent-navigation/primitives/apply-ui-command.test.tsx` and `apps/web/src/lib/core/agent-session/ui-client.test.ts` cover Undo, route matching, and tab identity.

## Prior art

- [#10136](https://github.com/macro-inc/macro/pull/10136): Introduced agent UI navigation.
