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
source: backfilled
---

# fix(agents): keep idle agent rows on one line in Home

[#13169](https://github.com/macro-inc/macro/pull/13169), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Home's agent-session rows render two lines tall with an empty second line.

## Fix

`AgentSessionRow` picked its two-line layout from `children().toArray().length`, which counts closed `<Show>` slots as `undefined` entries, so every row looked like it had metadata. It now counts only nodes that render.

## How it was found

_not recorded_

## Prevention

Added a test (Home and Agents sidebar surfaces): an idle chat row stays one line, a working row grows a second line for its activity text, and drops it when the line clears. The test fails without the fix.

Before and after, the real `AgentSessionRow` in a backend-free Vite harness (selected idle row, idle row, working row with an activity line):

| Before | After |
| --- | --- |
|  |  |

## Prior art

_not recorded_
