---
pr: 6759
title: "fix(input): fix vertical stability"
date: 2026-09-21
area: "input"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/agents-view.css"
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/inbox-view/components/HomeChatStart.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(input): fix vertical stability

[#6759](https://github.com/macro-inc/macro/pull/6759), merged 2026-09-21.

## Symptom

Opening repository settings could disturb the vertical position of the composer and greeting.

## Root cause

`ChatComposer.tsx` rendered repository settings above the input, and the new-chat layouts reserved a centered greeting row.

## Fix

`ChatComposer.tsx` renders the settings drawer after the input, and `agents-view.css` styles it as a footer. The Agents and Home layouts anchor their greeting above center.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/agents-view/components/ChatComposer.test.tsx` checks that the settings follow the input without remounting the editor.

## Prior art

None found.
