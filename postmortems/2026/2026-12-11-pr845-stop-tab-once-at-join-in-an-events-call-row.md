---
pr: 845
title: "fix(calendar): stop Tab once at Join in an event's call row"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/call/CalendarCallPresentation.test.tsx"
  - "apps/web/src/features/calendar/components/call/CalendarCallPresentation.tsx"
  - "apps/web/src/features/calendar/components/call/CallEditor.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr845-stop-tab-once-at-join-in-an-events-call-row.md"
severity: user-facing
source: written
---

# fix(calendar): stop Tab once at Join in an event's call row

[#845](https://github.com/macro-inc/macro-internal/pull/845).

## Symptom

In an event's details, Tab stopped twice on "Join meeting" in the call row, and
screen readers announced two identical buttons.

## Root cause

The read-only call row is itself a button that joins the call, labelled "Join
meeting", and the Copy and Join buttons sit over its end. The row was built as
the editable row's trigger, where it opens the call menu; read-only, it became a
second control for the same action and kept its Tab stop.

## Fix

With a call to join, the read-only row is a pointer shortcut: it leaves the Tab
order and is named by its own text (the provider and link), so Tab stops at Copy
and Join only. An editable row, and a read-only one with nothing to join, keep
their Tab stop. The phone composer's custom read-only row follows the same rule
through the summary's trigger.

## How it was found

Keyboard walk of the event details card on dev while verifying #756.

## Prevention

`CalendarCallPresentation.test.tsx` renders the read-only row with a call and
checks that its tab stops are Copy and Join only; it fails before the fix with
two "Join meeting" buttons. It also checks that an editable row keeps its stop.

## Prior art

- [macro#13539](https://github.com/macro-inc/macro/pull/13539): a booking page's month took a Tab stop per day; extra Tab stops are a defect here, fixed by leaving one stop per control.
- [macro#8546](https://github.com/macro-inc/macro/pull/8546): two close buttons in a split header did the same job; one control per action.
- [#605](https://github.com/macro-inc/macro-internal/pull/605): keyboard focus in the details card lands on the labelled card first; Tab order changes inside it keep that.
