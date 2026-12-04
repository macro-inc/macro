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
source: backfilled
---

# fix(email): parse Outlook-style 'LastName, FirstName' sender names

[#7429](https://github.com/macro-inc/macro/pull/7429), merged 2026-10-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Outlook typically formats sender names as "LastName, FirstName" instead of "FirstName LastName", which caused confusion when displaying sender names in email threads (e.g., someone named "Firstname Sexton" would appear as "Sexton").

## How it was found

_not recorded_

## Prevention

Added unit tests to verify behavior for:
- Standard "FirstName LastName" format
- Outlook-style "LastName, FirstName" format
- "LastName, FirstName MiddleInitial" format
- Edge cases (empty input, "the" prefix, trailing commas)

All 7 tests pass.


<div><a href="https://cursor.com/agents/bc-c3940beb-c4c5-4c93-9ba5-b82eb8164cf7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c3940beb-c4c5-4c93-9ba5-b82eb8164cf7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
