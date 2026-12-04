---
pr: 11675
title: "fix(calendar): keep Outlook's Teams block when a description is edited"
date: 2026-11-20
area: "calendar"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/conference_body.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/conference_body/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): keep Outlook's Teams block when a description is edited

[#11675](https://github.com/macro-inc/macro/pull/11675), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Macro's description editor shows a Teams meeting's invitation block and hands it back as plain paragraphs, so saving an edited description wrote that flattened copy to Outlook without the `me-email*` markers the block is found by; afterwards replacing the event to drop Teams refused with "This meeting's online details cannot be separated safely". `preserve_meeting_details` now removes the flattened block with the replacement's `without_meeting` matcher whenever the edited description still holds the old join link (compared entity-decoded, as the editor writes `&amp;`) and writes Outlook's own block from the current body back in its place, so the stored body keeps its markers. A description it cannot separate, such as a body an earlier save already flattened or one quoting the join link in the person's own text, is written as given, as before; events flattened before this change stay so until edited in Outlook.

This sends Microsoft no new kind of call: it is the same `PATCH` of `body.content` that `preserve_meeting_details` already sends in production when an edited description lacks the join link, which appends Outlook's own block from the current body. That existing re-append path is the precedent, and this change takes it for descriptions that still hold the flattened block too, so it is verified on dev after merge with the Outlook test inbox already linked there.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
