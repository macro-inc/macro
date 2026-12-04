---
pr: 3831
title: "fix: classify connected secondary inboxes as inbox-only"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/links/list.rs"
severity: user-facing
source: backfilled
---

# fix: classify connected secondary inboxes as inbox-only

[#3831](https://github.com/macro-inc/macro/pull/3831), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow-up to #3819. `is_inbox_only` is now true when a link's email differs from its macro user's own email — a secondary mailbox connected onto an account, which is just a mailbox, not a separately-loggable user. Separate accounts with their own macro id (a shared inbox you can log into) stay real users, so DM/assign keep working for them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
