---
pr: 13593
title: "fix(projects): start a timeline bar at a due date set before creation"
date: 2026-12-04
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/queries/project-timeline.test.ts"
  - "apps/web/src/features/projects/queries/project-timeline.ts"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
  - "apps/web/src/features/tasks-view/queries/task-gantt.ts"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-04-pr13593-start-a-timeline-bar-at-a-due-date-set-before-creation.md"
severity: user-facing
source: written
---

# fix(projects): start a timeline bar at a due date set before creation

[#13593](https://github.com/macro-inc/macro/pull/13593), merged 2026-12-04.

## Symptom

On the Projects timeline, a project with no Start Date whose due date was
earlier than the day it was created drew no bar and showed "End date precedes
start", for a start nobody set.

## Root cause

`projectTimelineDates` started a project without a Start Date at its created
date, so a due date before creation made a reversed interval. #13527 fixed the
same rule in the task timeline's own copy (`taskGanttDates`), and the project
mapping kept the old one.

## Fix

The rule now lives once in `@property/utils/start-due`: `timelineDates` starts
a bar without a Start Date at its due date when that came before its creation,
and `rescheduledStartDue` takes `startsAtDue` to also save the start such a bar
showed when a drag moves only its due date. The task and project mappings both
call them; the project drag goes through the new
`projectTimelineRescheduledEnds`. A due date without a time is now compared to
the creation by day, as the bar draws it, so one on the day of creation keeps
the created start and a drag no longer saves a Start Date nobody set.

## How it was found

Code reading while fixing the task timeline in #13527.

## Prevention

`project-timeline.test.ts` covers the mapping and the drag saves for a due date
before creation, whole-day and timed, and fails without the fix;
`start-due.test.ts` covers the shared rule. One rule for both timelines keeps
the two copies from drifting again.

## Prior art

- [#13527](https://github.com/macro-inc/macro/pull/13527): the task timeline's
  fix of the same bug; this PR moves its rule into the shared module.
- [#11977](https://github.com/macro-inc/macro/pull/11977)
  `postmortems/2026/2026-11-24-pr11977-read-a-timeline-bar-s-date-without-a-time-as-a-day.md`:
  the project mapping must name the same whole-day end as the task one.
- [#11994](https://github.com/macro-inc/macro/pull/11994)
  `postmortems/2026/2026-11-24-pr11994-cover-a-no-time-due-date-s-day-with-its-timeline.md`:
  drag saves must keep a start on or before the due date, or the server pulls
  it back; a derived start stays within that ordering.
- Pattern: each timeline fixed its own copy of the date rules, one surface at a
  time.
