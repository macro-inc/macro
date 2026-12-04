---
pr: 9551
title: "fix(comments): keep expanded comments and Open Session inside the card"
date: 2026-11-04
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/features/channel/Message/Content.tsx"
  - "apps/web/src/features/channel/Message/tests/collapsible-content.test.tsx"
severity: user-facing
source: backfilled
---

# fix(comments): keep expanded comments and Open Session inside the card

[#9551](https://github.com/macro-inc/macro/pull/9551), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Expanding a long document comment with Show more grew its margin card past the end of the document, so scrolling over it moved the page into blank space instead of through the comment. The expanded body now scrolls inside the card, capped at half the viewport so the whole card (with the reply box and Resolve) fits a laptop window, and Show less returns the preview to its top.

The Open Session link on an agent's comment ran past the card's right edge, because nothing on the sender line could wrap once the timestamp showed a date. The link now drops to its own line when the sender line is full. The sender line is shared with channel messages, so in a narrow pane a long sender name now stays whole and the link wraps, where before the name was truncated to make room.

Macro agent session: https://macro.com/app/agent/1759a113-18cd-5159-81d7-68f021bb7349

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/tests/collapsible-content.test.tsx`

## Prior art

_not recorded_
