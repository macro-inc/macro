---
pr: 2334
title: "fix(email): use soup mark-done for 'e' key instead of email archive"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/util/emailHotkeys.ts"
severity: user-facing
source: backfilled
---

# fix(email): use soup mark-done for 'e' key instead of email archive

[#2334](https://github.com/macro-inc/macro/pull/2334), merged 2026-04-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Removed the email-specific `e` hotkey (archive thread) from `block-email` so the soup-level "mark done" action handles it instead
- The soup mark-done action already calls `archiveEmail()` for email entities, so archiving still happens
- This makes `e` behave consistently across all block types: mark done + navigate to next item

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
