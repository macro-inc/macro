---
pr: 14421
title: "fix(tasks): keep due-time lengths in English until the date picker is translated"
date: 2026-12-06
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/property/editors/selectors/StartDueTimes.tsx"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-06-pr14421-keep-due-time-lengths-in-english-until-the-date-picker-is-translated.md"
severity: user-facing
source: written
---

# fix(tasks): keep due-time lengths in English until the date picker is translated

[#14421](https://github.com/macro-inc/macro/pull/14421), merged 2026-12-06.

## Symptom

In German, Japanese or any other non-English interface language, a task's due
times showed translated lengths ("1 Std.", "1時間") beside the picker's English
labels: "Set due time…", "Change day", "Remove time", "Clear date".

## Root cause

[#13805](https://github.com/macro-inc/macro/pull/13805) moved `formatDuration`
onto `t()` and kept lengths English only for hosts that pass no `labels`, the
shared range fields. `StartDueTimes` calls `endTimeOptions` directly, so the
change reached it too. That PR counted the task picker among the translated
surfaces, but its `taskDates` messages exist only in English.

## Fix

The task picker's time list moves from `StartDueTimes` into
`pickerTimeOptions` (`utils/start-due.ts`), which passes `english` to
`endTimeOptions`, so its lengths stay English beside its English labels. The tasks and calendar agent guides say so.

## How it was found

The dev walk of #13805 in German and Japanese, with a timed start and the due
times open in the task composer.

## Prevention

`start-due.test.ts` reads `pickerTimeOptions`' due times once German is
loaded and expects English lengths; it fails without the flag. Translating `taskDates` should remove the
flag in the same change, as Settings → Calendar's pass removed its English pins.

## Prior art

- [#13805](https://github.com/macro-inc/macro/pull/13805): introduced this; its
  list of untranslated hosts missed the task picker.
- [#13695](https://github.com/macro-inc/macro/pull/13695): translating a shared
  message changed an untranslated surface; the fix kept that surface English.
- [#13652](https://github.com/macro-inc/macro/pull/13652): translated the event
  schedule and gave untranslated hosts an English variant.
- [#13791](https://github.com/macro-inc/macro/pull/13791): kept the task
  properties' clock on the browser's language as a surface not translated yet.
- [#13802](https://github.com/macro-inc/macro/pull/13802): removed English pins
  once Settings → Calendar was translated.
