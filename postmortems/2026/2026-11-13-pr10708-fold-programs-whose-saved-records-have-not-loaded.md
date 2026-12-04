---
pr: 10708
title: "fix(agents): fold programs whose saved records have not loaded"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/AgentMessage.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
severity: user-facing
source: enriched
---

# fix(agents): fold programs whose saved records have not loaded

[#10708](https://github.com/macro-inc/macro/pull/10708), merged 2026-11-13.

## Symptom

Reopening an agent session could show separate Thought and empty program rows until the program records loaded.

## Root cause

`ToolGroupPart` counted no steps for a program without its saved execution record, so it could not fold the run.

## Fix

Use the folded tool receipt rows as fallback steps and include their failure state in `AgentMessage.tsx`. The group can render before saved execution records arrive.

## How it was found

_not recorded_

## Prevention

`AgentMessage.test.tsx` covers folding programs with intervening thoughts before their records load.

## Prior art

- [#10702](https://github.com/macro-inc/macro/pull/10702): introduced the program grouping this change makes independent of loaded records.
