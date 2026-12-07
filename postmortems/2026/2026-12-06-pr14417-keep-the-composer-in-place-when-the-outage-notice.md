---
pr: 14417
title: "fix(ai): keep the composer in place when the outage notice is dismissed"
date: 2026-12-06
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/agents-view.css"
  - "apps/web/src/features/agents-view/browser-test/new-conversation.tsx"
  - "apps/web/src/features/agents-view/browser-test/outage-notice.browser.e2e.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/home/components/HomeChatStart.tsx"
severity: user-facing
source: written
---

# fix(ai): keep the composer in place when the outage notice is dismissed

[#14417](https://github.com/macro-inc/macro/pull/14417).

## Symptom

On Home and the Agents new conversation page, dismissing the integrations
outage notice above the chat composer moved the composer up by about 37px.

## Root cause

The notice rendered as a sibling above the composer's grid, whose first row is
`max(0px, calc(40% - 60px))` of the grid's own height. The notice made the grid
shorter by its height plus margin (h), so the composer sat h lower but the 40%
row shrank by 0.4h: dismissing the notice moved the composer up by 0.6h.

## Fix

The notice now sits inside the grid's first row, the empty space above the
greeting, sized `minmax(max(0px, calc(40% - 60px)), auto)`: the row never
shrinks below its old fixed size and grows only for a notice taller than that,
so neither the notice nor a growing draft moves the composer. Agents passes it
through a new `notice` slot on `NewChatPage`; Home puts it in the row's
placeholder.

## How it was found

A user report; reproduced in a browser by measuring the composer's position
before and after dismissing the notice (37.2px on both surfaces).

## Prevention

`agents-view/browser-test/outage-notice.browser.e2e.ts` dismisses the notice
on the new conversation page and fails if the composer moves (it fails with the
old placement, 37.2px), and types a long draft in a short window and fails if
the greeting moves (it fails with a row that may shrink below 40% - 60px).

## Prior art

- [#6759](https://github.com/macro-inc/macro/pull/6759): content around the new
  chat composer must not change the rows above it; origin of the 40% grid.
- [#9171](https://github.com/macro-inc/macro/pull/9171): kept the new chat
  composer's height steady across the agent picker.
