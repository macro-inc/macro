---
pr: 9925
title: "fix(notifications-inbox): keep Mark done in one place on every card"
date: 2026-11-06
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/components/notification-row.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications-inbox): keep Mark done in one place on every card

[#9925](https://github.com/macro-inc/macro/pull/9925), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Mark done appeared in a different place depending on the card. On hover it
took the time's place, and the stack caret and unread dot followed the time,
so the button moved left by whatever came after it. Measured in the built
Notifications view, from the button's right edge to the card's right edge:

| Card | Before | After |
| --- | --- | --- |
| Single, read | 7px | 21px |
| Single, unread | 21px | 21px |
| Stack, read | 35px | 21px |
| Stack, unread | 49px | 21px |

Home's own rows show no Mark done button (desktop uses `e` and the row menu;
touch swipes), so this card is the only place with the problem.

## Fix

- `notification-row.tsx`: with a pointer, the first line now ends with the
  time, the stack caret, Mark done and then the unread dot. The dot stays at
  the card's edge, where it was. Mark done shows on hover in its own slot,
  empty otherwise, right before the dot, and the caret sits right before it.
  The time no longer hides on hover.
- A read card keeps an empty slot where the dot would be, so Mark done never
  moves. A single card needs no caret slot, because the caret sits left of
  the button.
- Touch gets neither slot and no button (swipe marks done). Phones and
  tablets look exactly as they did before.
- Small cards in an open stack keep their layout: Mark done takes the time's
  place, 7px from their own card's edge.
- `docs/agent-guide/notifications.md` describes the line and where Mark done
  sits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
