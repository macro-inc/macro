---
pr: 13810
title: "fix(home): focus the composer from the New button"
date: 2026-12-04
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/home-agent-composer.tsx"
  - "apps/web/src/features/home/home-view-context.test.tsx"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/home/home-view.tsx"
  - "docs/agent-guide/home.md"
  - "postmortems/2026/2026-12-04-pr13810-focus-the-composer-from-the-new-button.md"
severity: user-facing
source: written
---

# fix(home): focus the composer from the New button

[#13810](https://github.com/macro-inc/macro/pull/13810).

## Symptom

Clicking Home's **New** button on the idle start pane did nothing. The composer
did not take focus, and no chat was created.

## Root cause

**New** only called `closePreview()`, which navigates to the Home start route.
That navigation is a no-op when the start pane is already showing, so the
composer never remounts. The idle composer also sets `autoFocus={false}`, so
even a remount would not put the caret in the input.

## Fix

`startNewChat` bumps `newChatFocusRequest` and then closes the preview. The
idle composer applies a pending request from its effect and from
`registerFocus`, so the caret lands whether the pane was already showing or
the composer remounts after leaving a preview.

## How it was found

A user report that the new Home **New** button did nothing on the idle feed.

## Prevention

`home-view-context.test.tsx` checks that **New chat** navigates home from a
preview and bumps the focus request again when the start pane is already
showing. That second case fails on main.

## Prior art

- [#7129](https://github.com/macro-inc/macro/pull/7129): Agents' new-chat
  composer stayed unfocused when `showComposer()` ran on the page already
  showing; call the registered focus callback because navigation will not
  remount.
- [#10028](https://github.com/macro-inc/macro/pull/10028): Agents **New →
  Conversation** left focus on the menu trigger; move focus in close, not on
  the click that opens the menu.
- [#13307](https://github.com/macro-inc/macro/pull/13307): Home Enter on a
  focused button jumped into the composer; yield when a button owns Enter.

Pattern: when the destination pane is already mounted, autofocus does not
refire; keep an explicit focus callback or request.
