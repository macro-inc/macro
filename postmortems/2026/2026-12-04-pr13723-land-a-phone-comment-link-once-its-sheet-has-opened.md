---
pr: 13723
title: "fix(discussion): land a phone comment link once its sheet has opened"
date: 2026-12-04
area: "discussion"
crates:
  - "web"
paths:
  - "apps/web/src/components/discussion/AGENTS.md"
  - "apps/web/src/components/discussion/mobile-discussion.test.tsx"
  - "apps/web/src/components/discussion/mobile-discussion.tsx"
  - "postmortems/2026/2026-12-04-pr13723-land-a-phone-comment-link-once-its-sheet-has-opened.md"
severity: user-facing
source: written
---

# fix(discussion): land a phone comment link once its sheet has opened

[#13723](https://github.com/macro-inc/macro/pull/13723), merged YYYY-MM-DD.

## Symptom

On a phone, a comment notification or comment link opened the item's Discussion sheet with the comment highlighted, but often out of view below the sheet's visible part. On dev, a project's Notifications row missed on 3 of 4 taps and a task's on 1 of 5.

## Root cause

The sheet started landing on the comment as soon as the thread and the comment rendered. At that point the drawer was not yet positioned and had not slid in, so the thread had a height it does not keep (690 px in one trace, settling at 276 px). `scrollToRenderedTarget` counted the jump as landed, and `holdLinkedElement` kept the comment at that offset while the sheet settled at half height.

## Fix

The landing moves into `LandOnLinkedMessage`, rendered inside the sheet's drawer, and starts only once the drawer rests open: at an open snap point, not opening, snapping or being dragged, read from Corvu's drawer context. The open snap point is part of the check because Corvu paints once at the closed snap point, before its opening transition starts.

## How it was found

The dev walk after #13599 merged, at 390 px touch with real notifications between test accounts. The preview walk for #13599 had logged the miss once, and it was overlooked.

## Prevention

A unit test keeps the drawer's open transition running and checks that the sheet doesn't land until the transition ends; it fails without the fix. A second checks that a new link lands at once while the sheet rests open. A walk that checks a landing on a phone should check where the target sits within the sheet's scroll area, not within the window, and repeat the tap.

## Prior art

- [#13599](https://github.com/macro-inc/macro/pull/13599) postmortems/2026/2026-12-04-pr13599-open-comment-links-and-notifications-at-the-comment-on-a-phone.md: sent phone comment notifications and links into this sheet at the comment, which exposed the early landing.
