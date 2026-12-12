---
pr: 1240
title: "fix(teammate): treat an owner time zone this runtime doesn't know as none"
date: 2026-12-12
area: "teammate"
crates: []
paths:
  - "packages/teammate/behavior/context/owner-time-zone.ts"
  - "packages/teammate/behavior/context/test/settings.test.ts"
  - "postmortems/2026/2026-12-12-pr1240-treat-an-owner-time-zone-this-runtime-doesn-t-know-as-none.md"
severity: internal
source: written
---

# fix(teammate): treat an owner time zone this runtime doesn't know as none

[#1240](https://github.com/macro-inc/macro-internal/pull/1240).

## Symptom

If Macro answers an owner time zone the agent runtime's `Intl` can't use (a
user-set value, a newer IANA name, a legacy alias), the owner's day becomes
that zone and every date computed in it throws a RangeError: the budget
ledger's every spend record, and the prompt's `<current_time>`.

## Root cause

`ownerTimeZone` validated only the zone file read at start (`zoneIn`). `learn`
set the owner's day from Macro's answer unchecked and wrote it to the file;
`current` returned it unchecked.

## Fix

Macro's answer goes through `zoneIn` in `answer()`: an unknown zone counts as
none (UTC, an empty file line), logs a warning, and the read span records
`agent.owner_time_zone.outcome=unknown`.

## How it was found

Reading the code after #13511: the check guarded the file but not the live
answer.

## Prevention

`behavior/context/test/settings.test.ts` "a zone from Macro this runtime can't
keep time in counts as none": Macro answers `Mars/Olympus`, so `day()` is UTC,
the file holds an empty line, `current()` is undefined, the span says
`unknown`.

## Prior art

PR 14142 (`2026-12-05-pr14142-never-ask-the-owner-for-their-zone-when-macro-can-t-be-read.md`)
separated "Macro can't be read" from "Macro knows none"; this adds the third
case, a zone Macro names that the runtime can't use, folded into none.
