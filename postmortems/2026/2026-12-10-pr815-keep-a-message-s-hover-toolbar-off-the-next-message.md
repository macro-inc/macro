---
pr: 815
title: "fix(channels): keep a message's hover toolbar off the next message"
date: 2026-12-10
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/ActionMenu.tsx"
  - "apps/web/src/features/channel/Message/HoverActions.tsx"
  - "apps/web/src/features/channel/Message/hover-actions-position.test.ts"
  - "apps/web/src/features/channel/Message/hover-actions-position.ts"
  - "postmortems/2026/2026-12-10-pr815-keep-a-message-s-hover-toolbar-off-the-next-message.md"
severity: user-facing
source: written
---

# fix(channels): keep a message's hover toolbar off the next message

[#815](https://github.com/macro-inc/macro-internal/pull/815).

## Symptom

Hovering a tall channel message whose top was scrolled out of view showed its
toolbar on top of the next message. Moving the pointer toward the toolbar made
it disappear, so its actions could not be reached.

## Root cause

7117873e974 positioned the toolbar with Floating UI to fit it into narrow chat
panes, and added `flip` and a vertical `shift` against the message list for
every channel list. With the message's top out of view, `flip` placed the
toolbar under the message. Each list row is absolutely positioned with
`transform`, which makes it a stacking context, so the next row painted over
the toolbar and received the pointer; leaving the hovered row unmounts its
toolbar.

## Fix

The toolbar no longer flips. A `stayOnMessage` middleware slides it down into
view while the message's top is scrolled away, never past the message's bottom
edge, and lifts it at the list's bottom edge while keeping it in contact with
its own message. The horizontal fit for narrow lists is unchanged.

## How it was found

A user report with a screen recording, then code reading and a fixture that
renders the real message components in rows built like the list's.

## Prevention

`hover-actions-position.test.ts` runs `computePosition` with the toolbar's
middleware over fixed rects and fails if the toolbar ends below its message;
with the old middleware it lands 116 to 132 px past the message's bottom edge.

## Prior art

- [#2724](https://github.com/macro-inc/macro/pull/2724): removed a duplicate
  hover menu kept visible by a text selection; different cause.
- [#14354](https://github.com/macro-inc/macro/pull/14354): row growth moved
  the hover target and unmounted the toolbar; same list, different cause.
- [#984](https://github.com/macro-inc/macro-internal/pull/984): kept the
  toolbar on one row in narrow splits; it changed the same positioning but
  kept `flip`, so it did not fix this.
