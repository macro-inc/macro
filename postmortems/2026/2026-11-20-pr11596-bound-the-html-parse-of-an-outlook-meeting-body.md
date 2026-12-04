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
source: enriched
---

# fix(calendar): bound the HTML parse of an Outlook meeting body on edit

[#11596](https://github.com/macro-inc/macro/pull/11596), merged 2026-11-20.

## Symptom

Editing or replacing an Outlook meeting could use excessive memory and CPU while separating its conference block from the description.

## Root cause

`conference_body::split` parsed the complete meeting body with an unbounded HTML fragment parser. The parsed tree could grow far larger than the input.

## Fix

`conference_body::split` reuses the bounded HTML parser from `email_utils` and refuses clipped input before writing changes. The calendar error mapping surfaces that refusal, and the provider-block lookup walks the resulting tree once.

## How it was found

Measurements showed high memory and CPU use while parsing crafted large trees.

## Prevention

`conference_body/test.rs` covers preserving meeting blocks, nested blocks, and the bounded parse. `calendar_events/src/domain/mutations/test.rs` covers the refusal mapping.

## Prior art

None found.
