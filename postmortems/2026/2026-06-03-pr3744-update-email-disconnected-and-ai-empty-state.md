---
pr: 3744
title: "fix(style): Update email disconnected and AI empty state"
date: 2026-06-03
area: "style"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/empty-states.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/component/AI/component/McpSetupCards.tsx"
  - "js/app/packages/design/empty-state-ai.svg"
severity: user-facing
source: enriched
---

# fix(style): Update email disconnected and AI empty state

[#3744](https://github.com/macro-inc/macro/pull/3744), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`empty-states.tsx` adds an illustration and New Agent action to the AI empty state. The disconnected email view uses its empty state for guidance, and the MCP setup drawers start closed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
