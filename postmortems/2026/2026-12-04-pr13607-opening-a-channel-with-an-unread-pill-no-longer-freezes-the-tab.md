---
pr: 13607
title: "fix(channel): opening a channel with an unread pill no longer freezes the tab"
date: 2026-12-04
area: "channel"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/fixture.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/thread-list.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(channel): opening a channel with an unread pill no longer freezes the tab

[#13607](https://github.com/macro-inc/macro/pull/13607), merged YYYY-MM-DD.

## Symptom

Opening a conversation that showed the "Unread notification" pill froze the
tab: the main thread never went idle and the page stopped answering.

## Root cause

#13359 made the list's insets read the unread chip (`unread.chip()?.direction`)
so a pill pointing down reserves room at the end. The chip memo returns a new
object on every scroll state the list publishes, so the `insets` prop became a
new, equal object after every publish. `ThreadList`'s `on(insets)` effect
published again for it (`scheduleScrollState`), which recomputed the chip,
which changed the insets: a microtask loop that never yields. Any chip, above
or below, was enough.

## Fix

`Channel` reads the chip's direction through its own memo, so the insets change
only when the direction does. `ThreadList` ignores an insets value equal to the
previous one, so no caller can start the loop again.

## How it was found

Preview QA: one agent DM froze on open; CDP `Debugger.pause` samples all sat in
`emitScrollState` → `onThreadListScroll` → Solid updates.

## Prevention

`thread-list.browser.e2e.ts` mounts the list with insets that are a new object
after every publish (`?insetsFromScroll`) and checks publishing stops; it hangs
without the `ThreadList` guard.

## Prior art

Introduced by #13359 (no unread pill over the latest lines).
