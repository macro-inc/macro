---
pr: 9637
title: "fix(agents): collapse the archived section by default"
date: 2026-11-05
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
severity: user-facing
source: enriched
---

# fix(agents): collapse the archived section by default

[#9637](https://github.com/macro-inc/macro/pull/9637), merged 2026-11-05.

## Symptom

The Archived agents list occupied part of the sidebar without a way to collapse it.

## Root cause

`AgentsSidebar` did not use the sidebar's collapsible section for archived items.

## Fix

Use `CollapsibleSection` with a count and a collapsed default. Persist the open state in local storage.

## How it was found

_not recorded_

## Prevention

Updated `AgentsSidebar.test.tsx` to exercise the collapsed default and toggle.

## Prior art

None found.
