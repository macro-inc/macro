---
pr: 11596
title: "fix(calendar): bound the HTML parse of an Outlook meeting body on edit"
date: 2026-11-20
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "email_utils"
paths:
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar/conference_body.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/conference_body/test.rs"
  - "crates/email_utils/AGENTS.md"
  - "crates/email_utils/src/bounded_html.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): bound the HTML parse of an Outlook meeting body on edit

[#11596](https://github.com/macro-inc/macro/pull/11596), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Editing the description of an Outlook online meeting from Macro, and replacing an Outlook event, separate the Teams block from the user's own text (`conference_body::split`). That parsed the whole HTML body with `scraper::Html::parse_fragment`, with no bound. The body is not always the editing user's own: whoever else can write the event (a delegate, someone sharing the calendar, an organizer whose meeting lists no guests) or text pasted into it decides what is parsed. html5ever's memory follows the nodes it builds, not the bytes it reads: it rebuilds every still-open formatting element inside each new paragraph, attributes and all. Measured on main, `split` peaked at 1.7 GB on a 214 KB body (five `<b>` with long titles, then 50,000 `<p>`) and at 326 MB on 13 KB (1,000 distinct `<b>`, then 1,000 `<p>`), spent minutes of CPU on 40,000 nested `<div>`s, and then wrote the result back to Outlook.

The background Outlook sync is not affected: it stores the body as Graph returns it and never parses it. The parse runs only on those two Macro writes, and only for an online meeting the user may change, so an invitation's guest, whom Macro already refuses detail edits, never reaches it.

Finding the blocks also checked every `div`'s ancestors, which reads an ancestor's class list once per `div` inside it. Within the parse bounds, an 8 MB body (one wrapper with a million classes around 10,000 Teams-classed `div`s) took 14.7 s in a release build.

## Fix

```
Outlook event body (HTML from Graph)
  │
  ▼
email_utils::bounded_html::parse_fragment    Html::parse_fragment's tree below the limits (minus the node loss #11595 fixed)
  │
  ├─ clipped ─▶ refuse with CalendarProviderError::refused ("edit the event in Outlook")
  │             warn with body_bytes inside the mutation or replacement span; nothing is written
  │
  └─ whole ───▶ one walk: the outermost me-email* divs, in document order
                  └─▶ (description, meeting), both serialized from that same tree
```

The clip follows `email_utils::body_replyless::extract_reply_html`, which keeps a clipped body whole rather than transform a partial parse. Here the transformation is a write back to Outlook, so splitting a clipped tree would cut the user's description off at the clip. Refusing writes nothing and leaves the event as it is.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
