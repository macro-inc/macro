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
source: enriched
---

# fix(calendar): keep Outlook's Teams block when a description is edited

[#11675](https://github.com/macro-inc/macro/pull/11675), merged 2026-11-20.

## Symptom

After editing a Teams event description, removing its online meeting could fail because the details could no longer be separated safely.

## Root cause

The editor flattened the invitation block into paragraphs. `preserve_meeting_details` accepted that rewrite when it still contained the join URL, losing Outlook's block markers.

## Fix

The Outlook client recognizes the retained link after decoding HTML entities. The conference-body helper replaces the rewritten invitation with the original Outlook block.

## How it was found

_not recorded_

## Prevention

`crates/email_api_client/src/outbound/outlook/calendar/conference_body/test.rs` and `calendar/test.rs` cover preserving and replacing the meeting block.

## Prior art

None found.
