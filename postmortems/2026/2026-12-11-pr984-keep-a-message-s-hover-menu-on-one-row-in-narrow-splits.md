---
pr: 984
title: "fix(channel): keep a message's hover menu on one row in narrow splits"
date: 2026-12-11
area: "channel"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/channel/Message/ActionMenu.tsx"
  - "apps/web/src/features/channel/Message/HoverActions.tsx"
  - "apps/web/src/features/channel/Message/hover-menu-layout.ts"
  - "apps/web/src/features/channel/Message/hover-menu-layout.test.ts"
  - "apps/web/src/features/channel/Message/tests/action-menu.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/message-actions.ts"
  - "apps/docs/product/channels.mdx"
  - "postmortems/2026/2026-12-11-pr984-keep-a-message-s-hover-menu-on-one-row-in-narrow-splits.md"
severity: user-facing
source: written
---

# fix(channel): keep a message's hover menu on one row in narrow splits

[#984](https://github.com/macro-inc/macro-internal/pull/984).

## Symptom

In a narrow channel split, a message's hover menu broke onto a second row of
buttons that covered the message below.

## Root cause

The hover toolbar was `flex-wrap` and sized to its content, so once the split was
narrower than the full toolbar (time, reactions, task, chat, reply, copy, edit,
delete) the browser wrapped it instead of shortening it. Nothing decided what to
give up first.

## Fix

The toolbar no longer wraps. It measures its own content width against the room
the channel pane gives it and steps through fixed levels until it fits: copy
link, copy text, edit and delete move into a More actions menu; then task and
chat; then all but one quick reaction; then the time. Reply and the reaction
picker never collapse. The menu keeps the toolbar mounted until focus returns to
its trigger, so Escape does not strand focus on the page.

## How it was found

Reported with a screenshot of a two-row menu in a narrow split; reproduced on
the PR preview build at a 320px split.

## Prevention

`hover-menu-layout.test.ts` pins the collapse order and the level chosen for a
given measured width. `tests/action-menu.test.tsx` renders the real toolbar with
a controlled width and checks which actions stay on it at each step. Focus
return after Escape is only checked in a real browser: jsdom keeps Kobalte's
closed menu mounted, so the restore never runs there.

## Prior art

- [#12916](https://github.com/macro-inc/macro/pull/12916) (close menus on copy): changed how message copy actions
  behave inside menus; the More actions menu reuses the same copy handlers.
- [#3632](https://github.com/macro-inc/macro/pull/3632) (give the floating channel timestamp a solid panel): earlier
  hover-toolbar layout work in the same message row.
