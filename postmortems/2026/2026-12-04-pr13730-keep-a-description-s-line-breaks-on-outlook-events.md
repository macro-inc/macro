---
pr: 13730
title: "fix(calendar): keep a description's line breaks on Outlook events"
date: 2026-12-04
area: "calendar"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/description.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/description/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/replacement.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
severity: user-facing
source: written
---

# fix(calendar): keep a description's line breaks on Outlook events

[#13730](https://github.com/macro-inc/macro/pull/13730), merged 2026-12-04.

## Symptom

Events Macro created or edited on an Outlook calendar showed their whole
description on one line, in Outlook and in the invitation guests received. A
booking hosted on an Outlook calendar ran the host's lines and its "Manage this
booking" line together, so a reschedule could not relabel that line.

## Root cause

Macro's descriptions read like Google's: a newline is a line break, whether the
text is plain or plain lines followed by markup (a booking's text before its
generated Macro call paragraph). The Outlook adapter's `patch_body` and the
replacement path sent every description as `contentType: html` unchanged, and
Exchange reads a newline in HTML as a space.

## Fix

`description::html_body` turns a description into the HTML body Outlook
stores before it is sent: plain text escapes its angle brackets and turns line
breaks into `<br>`; text with tags turns the line breaks in its text into
`<br>`, leaving layout breaks next to block tags; a whole HTML document,
Outlook's own body coming back through an edit or a relabel, passes through.
The body stays HTML so Exchange keeps writing the Teams block with its markers.

## How it was found

A dev walk of the booking language work showed the Outlook copy of a booking
flattened, with the management line mid-line.

## Prevention

Unit tests on `html_body` (plain text, a booking's mixed text, editor HTML,
Outlook's own body, stray brackets, quoted attributes, styles) and a
`patch_body` test for a booking's description with its Macro call paragraph.
A real Outlook round trip checked that Exchange keeps the `<br>` breaks and
that a reschedule relabels the line on its own.

## Prior art

- [#12665](https://github.com/macro-inc/macro/pull/12665) postmortems/2026/2026-12-01-pr12665-send-an-empty-body-on-outlook-creates-with-no.md: anything but an HTML body makes Exchange write the Teams block without its markers, so the fix converts to HTML rather than sending text.
- [#11675](https://github.com/macro-inc/macro/pull/11675) postmortems/2026/2026-11-20-pr11675-keep-outlook-s-teams-block-when-a-description-is.md: `preserve_meeting_details` splices Outlook's block back in by its join link, so the conversion runs before it.
- [#7296](https://github.com/macro-inc/macro/pull/7296) postmortems/2026/2026-10-15-pr7296-render-html-in-calendar-invite-descriptions.md: the web reader treats a description as plain text only without a known tag; the server reuses that tag list.
