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
source: backfilled
---

# fix(calendar): send an empty body on Outlook creates with no description

[#12665](https://github.com/macro-inc/macro/pull/12665), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Given no body, Exchange writes a new Teams meeting's join block as plain text converted to HTML, without the `me-email` markers Macro separates the block by, so Replace without meeting refused every Teams event created in Macro with an empty description. Outlook `create_event` now always sends an HTML body, empty when the draft has no description, which is what an empty-string description already sent; a plain event created without a description now stores an empty body instead of Exchange's converted-text shell.

The email end-to-end suites fail on this branch as they do on main: `email_service` exits at startup with `missing required value: DEADSIMPLE_API_KEY` (main run 46567737094), before any scenario reaches calendar code.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
