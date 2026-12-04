---
pr: 8571
title: "fix(calendar): strip Macro call links from exported .ics files"
date: 2026-10-22
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_scheduling"
paths:
  - "crates/calendar_events/src/domain/ics.rs"
  - "crates/calendar_events/src/domain/ics/test.rs"
  - "crates/calendar_events/src/domain/meeting_links.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): strip Macro call links from exported .ics files

[#8571](https://github.com/macro-inc/macro/pull/8571), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The `.ics` export carries no join link, and the Forward by email body (#8555)
already strips a Macro call. The renderer, though, wrote the stored
description and location verbatim. A Macro call travels in those fields, so
its `Join Macro call: <url>` paragraph, and the location when the call set
it, reached every downloaded or forwarded file.

## Fix

- `calendar_events/src/domain/meeting_links.rs` already owns the Macro call
  shape: `attach_macro_call` writes it. It now also finds and strips it:
  - `first_macro_call_url` moves here unchanged from `calendar_scheduling`'s
    outbound `macro_services.rs`, which now imports it. The backend keeps one
    detector.
  - The new `strip_macro_call` follows the rules event details and the
    forward body apply in the web (`removeCalendarMacroCall`). That code is
    TypeScript and can't be called from the renderer. The rules:
    - the generated join line goes, with or without its URL, whichever
      call link it names, including the bracketed form html2text gives a
      link;
    - a location that is only the call link goes;
    - everything the user wrote stays, including the link pasted anywhere
      else.
- `domain/ics.rs` applies it after reducing the description to plain text.
  When the generated paragraph was the whole description, the export has no
  `DESCRIPTION`.
- The tests build the event with `attach_macro_call`, so they cover the
  exact shape the backend writes. The web writes the same shape.
- `docs/agent-guide/calendar.md` says the file leaves the call out.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
