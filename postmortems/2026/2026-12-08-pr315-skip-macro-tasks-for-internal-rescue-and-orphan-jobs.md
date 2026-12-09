---
pr: 315
title: "fix(teammate): skip Macro tasks for internal rescue and orphan jobs"
date: 2026-12-08
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/chat/DESIGN.md"
  - "packages/teammate/behavior/capabilities/chat/prompt.ts"
  - "packages/teammate/behavior/capabilities/jobs/tasks.ts"
  - "packages/teammate/behavior/capabilities/later/index.ts"
  - "packages/teammate/behavior/capabilities/later/test/later.test.ts"
  - "packages/teammate/behavior/capabilities/steer/DESIGN.md"
  - "packages/teammate/behavior/capabilities/steer/test/steer.test.ts"
  - "packages/teammate/behavior/contracts.ts"
  - "packages/teammate/behavior/events/handlers/later.ts"
  - "packages/teammate/behavior/events/handlers/steer.ts"
severity: user-facing
source: written
---

# fix(teammate): skip Macro tasks for internal rescue and orphan jobs

[#315](https://github.com/macro-inc/macro-internal/pull/315).

## Symptom

When a teammate's chat reply turn failed or ended without answering, visible Macro tasks titled `reply to your message` appeared in the Tasks panel.

## Root cause

`later().start` created a Macro task for every job with a `channelId`. Internal runtime follow-up jobs — `rescue` (unanswered chat reply retries) and `answerOrphans` (answering steering messages a finished job left unread) — must pass `channelId` and `root` so they reply in the right conversation, run the quiet watchdog, and accept steering, so both unconditionally created visible Macro tasks.

## Fix

Added an optional `internal?: boolean` flag on `WorkRequest` (matching the `internal` flag on runtime schedules), set it in `rescue` and `answerOrphans`, and skipped `tasks.create` in `later().start` when `internal === true` while preserving `asker` (`channelId`/`root`) and all reply/watchdog/steering behavior. `doLater` and call `handOff` continue creating Macro tasks whenever `channelId` is set.

## How it was found

Observed live when unanswered reply rescues showed up as `reply to your message` tasks in the Tasks panel.

## Prevention

- Unit tests in `later.test.ts` verify `rescue` creates no Macro task (`macroTaskId` is undefined, no `tasks` or timer calls) while preserving its reply target, quiet watchdog notice, and final reply, and verify `doLater` with `channelId` still creates and syncs a Macro task.
- Unit tests in `steer.test.ts` verify `answerOrphans` passes `internal: true`.

## Prior art

- [#14588](https://github.com/macro-inc/macro/pull/14588) `postmortems/2026/2026-12-07-pr14588-a-stalled-reply-never-shows-the-owner-runtime-wording-or-hangs-on-an-image.md`: renamed the rescue job's label to `reply to your message` for quiet-watchdog notices, assuming rescue jobs still got a Macro task.
- [#13342](https://github.com/macro-inc/macro/pull/13342) `postmortems/2026/2026-12-03-pr13342-mark-the-runtime-s-own-schedules-internal-where.md`: established marking runtime-owned work with `internal: true` where it is created rather than inferring or filtering by label.
