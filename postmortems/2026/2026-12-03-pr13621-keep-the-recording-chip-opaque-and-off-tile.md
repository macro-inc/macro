---
pr: 13621
title: "fix(calls): keep the recording chip opaque and off tile controls, and finish recording changes on shutdown"
date: 2026-12-03
area: "calls"
crates:
  - "call"
  - "document_storage_service"
  - "web"
paths:
  - "crates/call/src/domain/service/recording.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/test/recording.rs"
  - "services/document_storage_service/src/server.rs"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/components/RecordingStatus.tsx"
  - "apps/web/src/features/channel/Call/components/RecordingIndicator.tsx"
  - "apps/web/src/features/channel/Call/components/RecordingChangeDialog.tsx"
  - "apps/web/src/components/app/mobile/ConfirmDrawer.tsx"
  - "apps/web/src/features/channel/Call/primitives/use-leave-active-call.ts"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: written
---

# fix(calls): keep the recording chip opaque and off tile controls, and finish recording changes on shutdown

[#13621](https://github.com/macro-inc/macro/pull/13621), merged 2026-12-03.

## Symptom

In dark mode the owner's recording chip looked tucked behind the first tile's
border: the border and the green speaking ring showed through it, most visibly
after a resume, and focus did not come back to the chip after the confirm.
On phones 390 px wide or narrower, the persistent "Recording stopped" chip
covered the first tile's volume button and took its taps. The owner's chip
grew 4 px while a stop or resume was pending. A quick stop right after a resume
got 409 and a failure toast. A deploy could kill a recording stop or resume
mid-way, and a recorder that would not stop within about 8 s kept writing
silently. On the phone consent sheet, Join spun while Disconnect was pending,
and Disconnect did nothing while a channel join was still connecting.

## Root cause

The owner's chip is a secondary Button whose dark face is 4% white, and its
top edge sits on the first tile's top edge, so whatever the tile draws there
shows through. The confirm opens from the chip or a menu item and nothing
handed focus back when it closed.
The chip is absolute at the stage's top-left above the tiles, whose actions are
always visible at their top-right on phones; with two columns the two meet. The
pending spinner was 12 px in place of the 8 px dot. #13540 moved the media
steps to spawned tasks nobody awaited, gave a stop's media five tries and then
only a log, and answered 409 at once while another change held the recording.
`ConfirmDrawer` only knew a pending confirm, and `useLeaveActiveCall` left only
an active channel call.

## Fix

The chip sits on an opaque, rounded backing its own size in every state and
role. The confirm remembers the chip, or the More menu's button, and focuses
it when it closes.
Phone stages start below the chip while a call is recorded. The spinner sits
in a box the dot's size. The service tracks recording-change tasks
(`TaskTracker`) and the service awaits them after graceful shutdown; a recorder
still running after the hold is retried for about four minutes, counted by
outcome. A change waits up to 10 s for another's hold before 409. The confirm
sheet can show the cancel as pending, and Disconnect leaves a joining channel
call through the lifecycle, which cancels the join.

## How it was found

Code review of the merged follow-ups, with the overlap visible in the PR's own
phone screenshots.

## Prevention

A browser test asserts the chip's backing paints with alpha 1 and covers the
chip in dark and light mode for owner and participant, and that focus returns
to the chip or the More button after the confirm.
Browser tests at 360 and 390 px assert the stopped chip intersects no tile
volume button and that the button's centre hits it, and that the chip keeps its
box while pending. Service tests cover waiting for the hold, the runaway
recorder retries, and shutdown waiting for a running change.

## Prior art

- #13540: introduced the spawned media steps, the retries and the 409 being fixed.
- #13439: a failed resume runs the stop's cleanup; a failed stop needs the same follow-through.
- #13512: made the chip one fixed-geometry element; the spinner must fit the dot's box.
- #7024, #11447, #11274: work acknowledged before it was durable or awaited is lost on shutdown; drain it.
