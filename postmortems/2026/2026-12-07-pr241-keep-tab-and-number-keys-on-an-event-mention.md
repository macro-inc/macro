---
pr: 241
title: "fix(calendar): keep Tab and number keys on an event mention off the channel's tabs"
date: 2026-12-07
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/HoverCard.tsx"
  - "apps/web/src/lib/core/component/hover-card-keyboard.ts"
  - "apps/web/tests/functional/event-mention-keys.spec.ts"
  - "apps/web/tests/functional/event-mention-keys/fixture.tsx"
  - "apps/web/tests/functional/event-mention-keys/data.ts"
  - "apps/web/tests/functional/event-mention-keys/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep Tab and number keys on an event mention off the channel's tabs

[#241](https://github.com/macro-inc/macro-internal/pull/241).

## Symptom

In a channel, after Escape closed a mentioned event's card with the keyboard
still on the mention, Tab switched the channel from Messages to Attachments
(Shift+Tab to Participants) instead of moving on from the mention. A number
key on the mention switched tabs too, even with the card open.

## Root cause

#13785 attached the card's hotkey scope (`data-hotkey-scope`) to the mention
itself, a focusable element. `useViewTabHotkeys` treats a focused element
matching `PANE_FOCUS_SELECTOR`, which includes `[data-hotkey-scope]`, as the
pane, the way it treats a channel's message list, so the pane's Tab and number
keys took over whenever the mention had focus and no closer scope handled the
key.

## Fix

`HoverCard`'s `keyboard` option wraps the trigger in a `display: contents`
span that takes no focus, and `createHoverCardKeyboard` attaches the scope
there. Focus on the mention still bubbles to the wrapper and activates the
scope, so Tab into the card and Escape on the mention keep working, while the
mention itself is an ordinary control. `useViewTabHotkeys`' shared pane rule is
unchanged.

## How it was found

A dev keyboard walk of event mentions in a channel after #13785 merged.

## Prevention

A functional fixture (`tests/functional/event-mention-keys`) runs the real
`useViewTabHotkeys` over Messages, Attachments and Participants tabs on a split
scope, so a mention's keys meet the same pane rule as in a channel. Two
Chromium tests in the CI-wired functional suite cover Tab, Shift+Tab and the
number keys on a mention, with positive controls on the message list; both
fail with the earlier `HoverCard`.

## Prior art

- [#11752](https://github.com/macro-inc/macro/pull/11752): introduced the pane
  rule that a focused hotkey scope stands for its pane's Tab.
- [#11936](https://github.com/macro-inc/macro/pull/11936): narrowed pane focus
  for mouse-chosen destinations; the same rule, a different misfire.
- [#13785](https://github.com/macro-inc/macro/pull/13785): added the
  keyboard-reachable card and put its scope on the focusable trigger.
- [#9331](https://github.com/macro-inc/macro/pull/9331): a focused pill owns
  its key over the surrounding surface, the precedent for keeping a control's
  keys its own.
- [#12327](https://github.com/macro-inc/macro/pull/12327): a scope ref may
  re-run, so the wrapper's attach stays idempotent.
