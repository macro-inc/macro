---
pr: 13668
title: "fix(time-tracking): plan time on a task when asked to block time for it"
date: 2026-12-04
area: "time-tracking"
crates:
  - "sdk"
  - "docs"
paths:
  - "apps/docs/product/tasks.mdx"
  - "packages/sdk/src/entities/calendar/namespace.ts"
  - "packages/sdk/src/entities/tasks/namespace.ts"
  - "packages/sdk/src/entities/tasks/task.ts"
  - "packages/sdk/src/entities/time/namespace.ts"
  - "packages/sdk/src/entities/time/planned-session.ts"
  - "postmortems/2026/2026-12-04-pr13668-plan-time-on-a-task-when-asked-to-block-time-for-it.md"
severity: user-facing
source: written
---

# fix(time-tracking): plan time on a task when asked to block time for it

[#13668](https://github.com/macro-inc/macro/pull/13668), merged 2026-12-04.

## Symptom

An agent asked to "block 2 to 3 tomorrow for <task name>" drafted a calendar
event instead of planning time on that task; told it was a task, it planned
the session. Asked to remove the session, it needed two passes to find how.

## Root cause

The calendar's `@routing` sentence claimed every request about time on the
calendar, and neither its guidance nor the time namespace's told the agent
that a name after "for" may be one of the user's tasks. The docs an agent
sees are chosen per turn from the user's message, so a short "block … for X"
brought in the calendar's guidance alone. Nothing where planning is
documented said that `remove()` on the returned session undoes it or that
`task.plannedSessions()` finds it again.

## Fix

The time namespace's `@agent` guide and the calendar's "Creating events"
section both say to search the user's tasks first when they block or set
aside time "for" something without calling it a meeting or naming anyone to
invite: one clear match is planned on, none drafts the event as before, and
several or a weak match is asked about. The calendar's `@routing` leaves time
set aside for a task to `task.planTime`, and the tasks routing sentence names
blocking time for a task. `task.planTime`, `PlannedSession` and its
`remove()` say how to undo a plan and find it later.

## How it was found

A dev agent check after planned sessions reached the SDK, with a throwaway
task.

## Prevention

The guidance sits in both entities a "block … for X" prompt can route to,
since either may be the only one an agent reads. Fresh agent sessions on dev
check a bare task name, a name that matches nothing, and a remove once the
SDK release carrying it reaches dev.

## Prior art

- #9859: agents could not find the method they needed because the SDK docs
  did not name it where they read; here `remove()` and `plannedSessions()`
  are named where planning is documented.
- #10439: SDK docs are routed per turn on the user's message, so guidance an
  agent needs for a short prompt must sit in the entity that prompt routes
  to; the calendar carries the task search too.
- #11145: the code-mode catalog can hide accessor methods, so the generated
  catalog was checked for the new `planTime` and `remove()` text.
