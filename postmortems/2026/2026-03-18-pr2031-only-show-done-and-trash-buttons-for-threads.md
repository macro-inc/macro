---
pr: 2031
title: "fix(block-email): only show Done and Trash buttons for threads owned by the user"
date: 2026-03-18
area: "block-email"
crates: []
paths:
  - "js/app/packages/block-email/component/TopBar.tsx"
severity: user-facing
source: backfilled
---

# fix(block-email): only show Done and Trash buttons for threads owned by the user

[#2031](https://github.com/macro-inc/macro/pull/2031), merged 2026-03-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Hide the **Done** and **Trash** buttons in the email thread top bar when the current user does not own the thread
- Ownership is determined by checking if the thread link_id matches any of the user email account link IDs via useEmailLinksQuery
- Uses the existing condition field on BlockTool to conditionally render the buttons

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
