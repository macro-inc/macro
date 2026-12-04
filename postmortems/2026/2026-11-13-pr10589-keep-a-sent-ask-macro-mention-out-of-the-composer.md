---
pr: 10589
title: "fix(agents): keep a sent Ask Macro mention out of the composer on Back"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): keep a sent Ask Macro mention out of the composer on Back

[#10589](https://github.com/macro-inc/macro/pull/10589), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Ask Macro opens the Agents composer with the mention as a route param that its history entry keeps, so Back, Forward or returning to the Agents view delivered it again and the composer wrote the mention that was already sent (or the original mention over newer unsent text) back into the draft. The Agents view now records on the history entry which composer request seeded its draft, writes that record as soon as it seeds (on the native apps a stacked Agents pane can unmount without ever leaving its entry), and seeds each request only once, so a new Ask Macro still fills the composer and unsent drafts still come back. The effect also ignores content updates that keep the same request, which used to pull the view back to the composer page.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/views/AgentsView.test.tsx`

## Prior art

_not recorded_
