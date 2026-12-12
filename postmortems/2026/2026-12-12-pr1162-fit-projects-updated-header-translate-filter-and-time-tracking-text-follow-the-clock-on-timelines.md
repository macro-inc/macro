---
pr: 1162
title: "fix(tasks): fit Projects' Updated header, translate filter and time-tracking text, follow the clock on timelines"
date: 2026-12-12
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/gantt/gantt-bar.test.ts"
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-context.ts"
  - "apps/web/src/components/gantt/gantt-create-area.tsx"
  - "apps/web/src/components/gantt/gantt-hours.tsx"
  - "apps/web/src/components/gantt/gantt-markers.tsx"
  - "apps/web/src/components/gantt/gantt-time.ts"
  - "apps/web/src/components/gantt/gantt-undated-chip.tsx"
  - "apps/web/src/components/gantt/gantt.tsx"
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
  - "apps/web/src/components/ui/components/MultiSelectItemContent.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/features/projects/views/projects-gantt.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/task-list.css"
  - "apps/web/src/features/tasks-view/views/task-gantt-view.tsx"
  - "apps/web/src/features/time-tracking/views/project-time.test.tsx"
  - "apps/web/src/features/time-tracking/views/shared/project-time-parts.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en/time-tracking.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
  - "apps/web/tests/ui/i18n/menus.browser.e2e.ts"
  - "apps/web/tests/ui/i18n/menus.tsx"
  - "postmortems/2026/2026-12-12-pr1162-fit-projects-updated-header-translate-filter-and-time-tracking-text-follow-the-clock-on-timelines.md"
severity: user-facing
source: written
---

# fix(tasks): fit Projects' Updated header, translate filter and time-tracking text, follow the clock on timelines

[#1162](https://github.com/macro-inc/macro-internal/pull/1162).

## Symptom

In German the Projects list's Updated header read "tualisiert", cut off on the
left. Multi-select filter rows (Drive's Type, Tasks' Priority) kept an English
"Only" button, time tracking read "Erfasst in Dezember", and task and project
timelines wrote "16:15" for a due time the list showed as "4:15pm" under a
12-hour account setting.

## Root cause

- The project rows' `--task-col-timestamp: 4.5rem` rule had three classes and
  beat the two-class rule that sizes the column from the header's measured
  width, so a translated header longer than 4.5rem overflowed its cell. #1138
  translated that header and exposed it.
- The shared multi-select row fell back to a literal `'Only'` and chose its
  aria label by comparing the visible label to `'All'`; the soup filter bar
  passed literal `'All'`/`'Only'`. The button was absolutely positioned over a
  fixed `pr-14` slot sized for the English word.
- "Logged in {{period}}" spliced a month, a week range or a year into one
  sentence, which can't take the right preposition and case for each.
- The timeline formatters used the locale's default clock; nothing passed them
  the account's 12- or 24-hour setting, which the list and pill already read.

## Fix

The project column takes `max(4rem, measured header) + 0.5rem`. The Only and
All buttons use `viewMenus.only`/`all`, take their aria label from the host,
and sit in the row after the name so a long translation truncates the name
instead of covering it. The period label is three whole messages per
language, chosen by the period's span. `Gantt.Root` takes an optional `clock`
that every time formatter on the chart uses; the Tasks and Projects timelines
pass the calendar preferences' `timeFormat`, and the English-only database
timeline passes none.

## How it was found

A walk of Tasks, Projects and Drive on dev in German and Japanese, on desktop
and at phone width, after #1138 shipped. Review found the fixed button slot.

## Prevention

- The i18n menu-width suite renders the real Projects header and long-name
  multi-select rows in every language and fails when a column header's label
  leaves its cell or a row's Only/All button overlaps its name.
- Unit tests: the German Only and All buttons (`Dropdown.test.tsx`,
  `search-facet-chip.test.tsx`), the German period label per span
  (`project-time.test.tsx`), and a timed bar's label on each clock setting
  (`gantt-bar.test.ts`). Each fails without its fix.

## Prior art

- macro-inc/macro#14421: check every caller before translating a shared default; the Only
  button's hosts were checked, and the still-English ones already show this
  menu's other controls translated.
- #1105 and #1138: write a whole message per case rather than splicing a word
  into a sentence, as the period label now does.
- macro-inc/macro#11701, #11725 and #13791: pass the persisted clock setting through to time
  formatting and keep the locale's own clock when there is none.
