---
pr: 13169
title: "fix(agents): keep idle agent rows on one line in Home"
date: 2026-12-02
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionRow.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
severity: user-facing
source: enriched
---

# fix(agents): keep idle agent rows on one line in Home

[#13169](https://github.com/macro-inc/macro/pull/13169), merged 2026-12-02.

## Symptom

Idle agent session rows on Home used a two-line layout with an empty second line.

## Root cause

In `AgentSessionRow.tsx`, `children().toArray().length` counted undefined children from closed conditional slots as metadata.

## Fix

Check whether any metadata child actually renders. Use the two-line row only while such a child exists.

## How it was found

A Home screenshot showed an idle row at the two-line height with no activity text.

## Prevention

Add idle, active, and cleared activity cases in `features/agents-view/components/AgentsSidebar.test.tsx`.

## Prior art

None found.
