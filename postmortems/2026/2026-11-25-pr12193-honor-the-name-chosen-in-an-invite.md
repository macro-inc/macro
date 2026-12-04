---
pr: 12193
title: "fix(starter-agent): honor the name chosen in an invite"
date: 2026-11-25
area: "starter-agent"
crates:
  - "starter-agent"
paths:
  - "docs/agent-guide/settings.md"
  - "docs/design/agent-teammates.md"
  - "packages/starter-agent/AGENT.md"
  - "packages/starter-agent/AGENTS.md"
  - "packages/starter-agent/README.md"
  - "packages/starter-agent/behavior/capabilities/identity/prompt.ts"
  - "packages/starter-agent/behavior/capabilities/identity/test/identity.test.ts"
  - "packages/starter-agent/behavior/events/handlers/identity.ts"
severity: user-facing
source: backfilled
---

# fix(starter-agent): honor the name chosen in an invite

[#12193](https://github.com/macro-inc/macro/pull/12193), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

A name-only invite saves the chosen name in the agent settings. Until
identity memory exists, the wake prompt still tells the agent it has no
name and tells it to ask the owner what to call it.

## Fix

- Use the configured name when the agent has no identity memory.
- Keep identity memory authoritative and keep the onboarding question
  for an agent whose settings have no usable name.
- Adapt the name-aware prompt from #11198 independently of its greeting
  changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/starter-agent/behavior/capabilities/identity/test/identity.test.ts`

## Prior art

_not recorded_
