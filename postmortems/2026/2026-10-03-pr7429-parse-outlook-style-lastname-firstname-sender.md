---
pr: 7429
title: "fix(email): parse Outlook-style 'LastName, FirstName' sender names"
date: 2026-10-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-message/core/name.test.ts"
  - "apps/web/src/features/email-message/core/name.ts"
severity: user-facing
source: enriched
---

# fix(email): parse Outlook-style 'LastName, FirstName' sender names

[#7429](https://github.com/macro-inc/macro/pull/7429), merged 2026-10-03.

## Symptom

Some email thread rows displayed the sender's surname where a first name was expected.

## Root cause

`getFirstName` returned the first space-delimited token even for names formatted as surname, given name.

## Fix

In `email-message/core/name.ts`, use the first token after a comma when present. Otherwise use the first token of the trimmed input.

## How it was found

_not recorded_

## Prevention

Added standard-name, comma-format, and edge-case coverage in `email-message/core/name.test.ts`.

## Prior art

None found.
