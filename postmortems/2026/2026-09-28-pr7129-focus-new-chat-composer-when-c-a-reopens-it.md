---
pr: 7129
title: "fix(agents): focus new-chat composer when c\u2192a reopens it"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: enriched
---

# fix(agents): focus new-chat composer when c→a reopens it

[#7129](https://github.com/macro-inc/macro/pull/7129), merged 2026-09-28.

## Symptom

The `c` then `a` shortcut could leave the new-conversation editor unfocused when that page was already open.

## Root cause

`showComposer` made no state change in the new-page state, so the existing `ChatComposer` did not remount and its one-shot autofocus never fired again.

## Fix

`AgentsView.tsx` registers the composer's focus callback through `NewChatPage`. `showComposer` calls it directly when the composer is already open.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
