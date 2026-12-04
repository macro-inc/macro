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
source: backfilled
---

# fix(agents): collapse the archived section by default

[#9637](https://github.com/macro-inc/macro/pull/9637), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

The Archived list in the agents sidebar always took up a quarter of the sidebar, and there was no way to put it away.

## Fix

- Archived now uses the sidebar's `CollapsibleSection`, the same as Open PRs and Conversations: a header with the count, a chevron toggle, and the list underneath.
- It starts collapsed. The open/closed state is saved in local storage (`agents-archived-open`, the same approach Reviews uses), so it stays the same across navigation and reloads.
- The sidebar test now expects the collapsed default and opens the section with the toggle.

| | Desktop | Phone |
| --- | --- | --- |
| Before |  |  |
| After (default, collapsed) |  |  |
| After (expanded) |  | |

MACRO-4567

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`

## Prior art

_not recorded_
