---
pr: 13659
title: "fix(channels): give the focus back when a channel's find bar closes"
date: 2026-12-04
area: "channels"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/channels.mdx"
  - "apps/web/src/features/block-agent/CHANNEL_BLOCK_NOTES.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/fixture.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/thread-list.browser.e2e.ts"
  - "apps/web/src/features/channel/Channel/browser-test/vite.config.ts"
  - "apps/web/src/features/channel/Channel/create-channel-find-bar.ts"
  - "apps/web/src/lib/core/component/FindBar.tsx"
  - "apps/web/src/lib/core/component/createFindBarController.ts"
  - "docs/agent-guide/channels.md"
  - "postmortems/2026/2026-12-04-pr13659-give-the-focus-back-when-a-channels-find-bar.md"
severity: user-facing
source: written
---

# fix(channels): give the focus back when a channel's find bar closes

[#13659](https://github.com/macro-inc/macro/pull/13659), merged 2026-12-04.

## Symptom

Closing a channel's find bar with Escape, its close button or Cmd+F left the
focus on the page body: the next key reached neither the composer nor the
message list, whichever had the focus when the bar opened.

## Root cause

The find bar's field holds the focus while the bar is open, and closing the bar
unmounts it. `createFindBarController` opened and closed the bar without
recording what had the focus before it opened, so nothing gave the focus back
and the browser dropped it to the body.

## Fix

`createFindBarController` records where the focus came into the field from:
what had it when the bar opened, and again whenever the person goes back into
the field (`Cmd+F`, a click or a tap) from outside the bar. The field's first
focus does not count, since a modal menu gives its own button the focus
between opening the bar and the field taking it. Every close path
(Escape, the close button, `Cmd+F` while the field has the focus) gives the
focus back there; an editor takes it through its own `focus()`, which keeps
its caret, since the browser's alone puts the caret at the editor's start.
When nothing had the focus, as when the channel's menu opens the bar, or that
element is gone or hidden, the surface's fallback takes it; the channel passes its message list, as
the composer's own Escape does.

## How it was found

Code reading and a dev walk while checking find in a channel for another
search fix; on dev, all eight open and close paths left the focus on the body.

## Prevention

The channel's backend-free browser fixture (`?find`) puts the find bar over a
focusable message list and a real Lexical composer. Its tests close the bar
with Escape, the close button and `Cmd+F`; open it from a menu that takes
its item away and gives its button the focus before the field takes it, as
the channel's modal menu does; go back into the field from the list by
shortcut and by click; and edit the draft while the bar is open, then check
where the focus lands and where typing goes. Each fails on main's controller.

## Prior art

- [#8731](https://github.com/macro-inc/macro/pull/8731) postmortems/2026/2026-10-24-pr8731-return-focus-to-the-attachment-chip-when-the.md: a dialog opened from state had no trigger to return focus to; capture the opener at open and focus it on close.
- [#13391](https://github.com/macro-inc/macro/pull/13391) postmortems/2026/2026-12-03-pr13391-return-focus-to-the-list-when-clear-takes-the.md: unmounting the focused control sent focus to the body; refocus the origin when the focused element is removed.
- [#13237](https://github.com/macro-inc/macro/pull/13237) postmortems/2026/2026-12-03-pr13237-give-the-list-back-the-keyboard-after-undo-of-an.md: a close path never returned focus to the list, leaving its shortcuts dead until a click.

Pattern: UI that unmounts while holding the focus keeps no record of where the focus came from, so it falls to the body; record the origin on open and give it back on close, with a fallback for an origin that is gone.
