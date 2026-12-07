---
pr: 8032
title: "fix(agents): gate @claude and a teammate behind their rollout flags"
date: 2026-10-14
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/use-agent-mention-users.test.ts"
  - "apps/web/src/features/channel/use-agent-mention-users.ts"
  - "apps/web/src/features/property/queries/agent-assignees.test.ts"
  - "apps/web/src/features/settings/Harness.test.tsx"
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/lib/core/claude/flag.ts"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(agents): gate @claude and a teammate behind their rollout flags

[#8032](https://github.com/macro-inc/macro/pull/8032), merged 2026-10-14.

## Symptom

A user could start a Claude agent from a channel mention while the rollout flag was off.

## Root cause

The composer mention list and Runtimes settings no longer consulted the Claude or Codex rollout checks.

## Fix

`use-agent-mention-users.ts` and `Harness.tsx` use the rollout access hooks before exposing those runtimes. The agent assignee choices use the same access policy.

## How it was found

A user started a session through a mention while flag configuration showed it was disabled.

## Prevention

`use-agent-mention-users.test.ts`, `agent-assignees.test.ts`, and `Harness.test.tsx` cover rollout-gated availability.

## Prior art

- [#6510](https://github.com/macro-inc/macro/pull/6510): Removed the rollout checks from mention and runtime entry points.
