---
pr: 9454
title: "fix(agents): show the agent API key as optional"
date: 2026-11-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.test.tsx"
  - "apps/web/src/features/settings/Agents.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(agents): show the agent API key as optional

[#9454](https://github.com/macro-inc/macro/pull/9454), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

In the agent editor, picking an Anthropic or OpenAI model under **In Macro** put an API key box straight under Model, styled like the required fields, with no sign it could be skipped. Agents run on Macro usage without a key, so it read as a required step that isn't one.

## Fix

- The key collapses to a one-line `Anthropic API key · Optional` row with **Add key** and "Runs on Macro usage unless you add one."
- **Add key** reveals the write-only field, still labelled Optional, with copy saying the key bills this agent's usage to the provider account and can be left empty; **Cancel** clears and hides it.
- A saved key starts expanded with **Remove**, as before. On plans without agent keys the row only explains they're part of Premium and Max, with no field.
- Same behaviour on phones; the settings agent guide describes the row.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/Agents.test.tsx`

## Prior art

_not recorded_
