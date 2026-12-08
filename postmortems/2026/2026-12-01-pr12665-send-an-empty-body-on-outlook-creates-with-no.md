---
pr: 12665
title: "fix(calendar): send an empty body on Outlook creates with no description"
date: 2026-12-01
area: "calendar"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
severity: user-facing
source: enriched
---

# fix(calendar): send an empty body on Outlook creates with no description

[#12665](https://github.com/macro-inc/macro/pull/12665), merged 2026-12-01.

## Symptom

Replace without meeting refused Outlook meetings created in the app with no description.

## Root cause

Omitting the body let Exchange create a converted text join block without the markers used to separate meeting content.

## Fix

`crates/email_api_client/src/outbound/outlook/calendar.rs` sends an HTML body for every create. A draft without a description uses an empty body, which allows Exchange to add its marked join block.

## How it was found

_not recorded_

## Prevention

`crates/email_api_client/src/outbound/outlook/calendar/test.rs` checks that a meeting with no description sends an empty HTML body.

## Prior art

- [#11675](https://github.com/macro-inc/macro/pull/11675): Earlier work preserving the meeting join block through description editing.
