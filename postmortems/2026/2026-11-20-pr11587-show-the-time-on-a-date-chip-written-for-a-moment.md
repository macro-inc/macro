---
pr: 11587
title: "fix(mentions): show the time on a date chip written for a moment"
date: 2026-11-20
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DateMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DateMention.tsx"
  - "apps/web/src/lib/core/util/dateMention.test.ts"
  - "apps/web/src/lib/core/util/dateParser.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.test.ts"
  - "apps/web/src/lib/core/util/dateSearch/useDateSearch.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(mentions): show the time on a date chip written for a moment

[#11587](https://github.com/macro-inc/macro/pull/11587), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

An agent's team availability answer listed busy blocks as date chips reading "Today to Today": the times never showed, and pressing a chip opened a date-only picker. The agent writes a moment exactly as its mention instructions say, as `<m-date-mention>{"date":"2026-11-20T15:15:00+00:00","displayFormat":"3:15 PM"}</m-date-mention>`. The chip ignored both the time and the stored label and rendered only the relative day. Notion imports keep a time the same way and lost it too.

## Fix

- A date chip whose stored label names a time of day ("3:15 PM", "15:15") and whose `date` is a timestamp now shows that moment's day and time in the viewer's zone, with the label the app's date pickers already use (`formatDateWithContext`: "Today, 3:15 PM", "Tomorrow, 9:00 AM", "Nov 30 at 3:15 PM").
- Every other chip keeps its day-only label. A chip picked in the editor is a timestamp at its author's local midnight with a day label ("Tomorrow"), so it stays a day for a viewer in any zone; a bare `YYYY-MM-DD` stays a day whatever its label says.
- The change is in the shared Lexical `DateMention` decorator (`formatMentionLabel` in `core/util/dateParser.ts`), so agent replies, documents and channel messages all pick it up. Spreadsheet date pills use their own renderer and never carry a time, so they are unchanged.
- `formatDateWithContext` now counts calendar days with `differenceInCalendarDays`, as `formatRelativeDay` does. It divided the gap between local midnights by 24 hours, so across a 23-hour day tomorrow read as "Today" and across a 25-hour day yesterday read as a plain date. The date pickers that already use it get the same correction.
- Tests: `formatMentionLabel` cases, a `DateMention` component test that fails on main ("Today" instead of "Today, 3:15 PM"), and daylight-saving cases for `formatDateWithContext` in New York.
- Docs: the ai-chat agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DateMention.test.tsx`
- `apps/web/src/lib/core/util/dateMention.test.ts`
- `apps/web/src/lib/core/util/dateSearch/useDateSearch.test.ts`

## Prior art

_not recorded_
