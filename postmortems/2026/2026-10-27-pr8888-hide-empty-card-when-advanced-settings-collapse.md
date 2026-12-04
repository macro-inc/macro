---
pr: 8888
title: "fix(agents): hide empty card when advanced settings collapse"
date: 2026-10-27
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Agents.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(agents): hide empty card when advanced settings collapse

[#8888](https://github.com/macro-inc/macro/pull/8888), merged 2026-10-27.

## Symptom

Collapsing Advanced in the agent editor left an empty padded card below the heading.

## Root cause

The controls were conditionally shown inside a `SettingsSection` whose surface always rendered.

## Fix

`Agents.tsx` passes the expansion state through `AgentFormSection`. `settings/primitives.tsx` renders the section surface only when expanded while retaining the heading.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
