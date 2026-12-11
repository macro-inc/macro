---
pr: 978
title: "fix(notifications): keep a scrolled list in place when another Notifications split is open"
date: 2026-12-11
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-scroll-anchor.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-scroll-anchor.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
severity: user-facing
source: written
---

# fix(notifications): keep a scrolled list in place when another Notifications split is open

[#978](https://github.com/macro-inc/macro-internal/pull/978).

## Symptom

With two Notifications splits open, opening a notification (a channel message,
a task or document comment, an email) or marking one done in a scrolled list
sent that list far down by itself, often thousands of pixels in a fraction of
a second.

## Root cause

Before the list's rows change, the view notes the first visible card and its
position, then for 12 animation frames adds `card.top - noted.top` to the
list's `scrollTop` so a change above doesn't move what is being read. It found
the card with `document.getElementById`. Both splits render the same cards
under the same DOM ids, so the lookup returned the other split's card, which
the correction never moves: every frame added the same offset again (150 px
became 1950 px). With one Notifications split there was no jump. The hold has
behaved this way since the unified Notifications view landed (#8719), so it
was not a recent regression.

## Fix

The hold now looks the card up among the cards inside its own list's scroll
container, and moved out of the view into `createInboxScrollAnchor` with an
injectable frame scheduler so it can be tested.

## How it was found

User report, reproduced on dev with two Notifications splits by recording
every `scrollTop` write with its stack: all twelve came from the hold loop.
The same jump reproduced on a build of the previous release.

## Prevention

`inbox-scroll-anchor.test.ts` lays out two lists with the same card ids, the
other split first in the document, and checks the scrolled list ends where its
anchor card belongs; with the document-wide lookup it ends at 1950 instead of
190. The feature's AGENTS.md now says row lookups stay inside the list's own
viewport.

## Prior art

- [#8247](https://github.com/macro-inc/macro/pull/8247): the email list's scroll anchor, the likely model for this hold; it measures against the list's own scroller.
- [#10422](https://github.com/macro-inc/macro/pull/10422): the shared `scrollAnchor` measures relative to the scroll container, not the document.
- No earlier fix for duplicate DOM ids across splits was found.
