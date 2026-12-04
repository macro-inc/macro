---
pr: 8665
title: "fix(agents): use theme tokens for conversation settings"
date: 2026-10-23
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Tabs.tsx"
  - "apps/web/src/features/agents-view/agents-view.css"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): use theme tokens for conversation settings

[#8665](https://github.com/macro-inc/macro/pull/8665), merged 2026-10-23.

## Symptom

The conversation settings drawer and Chat/Code toggle could retain fixed neutral colors when the theme changed.

## Root cause

`Tabs.tsx` hard-coded colors for light and dark tracks, and the drawer styles used separate background color rules.

## Fix

`Tabs.tsx` and `agents-view.css` use theme-derived colors for the drawer, track, and selected segment. The drawer retains a tint to distinguish its lower edge.

## How it was found

_not recorded_

## Prevention

`docs/agent-guide/ai-chat.md` records how the controls should appear in colored themes.

## Prior art

None found.
