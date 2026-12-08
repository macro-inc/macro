---
pr: 7077
title: "fix(agents): collapse navigation into an overlay in narrow splits"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: enriched
---

# fix(agents): collapse navigation into an overlay in narrow splits

[#7077](https://github.com/macro-inc/macro/pull/7077), merged 2026-09-28.

## Symptom

In a narrow Agents split, the docked Conversations sidebar squeezed the composer and wrapped its heading.

## Root cause

`AgentsView.tsx` overrode the shell's layout breakpoint with a zero-width threshold that could not activate.

## Fix

The view removes the override and uses the shared 720 px narrow breakpoint. The shell can switch the sidebar to an overlay before the two docked panes compress the composer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
