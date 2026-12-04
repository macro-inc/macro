---
pr: 5073
title: "fix(email): scope contact lookup to link_id in link_has_any_message_with"
date: 2026-07-22
area: "email"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-8836199bec1d69563bff190098f2e2a3aa14d1d50a9fc9befcadd70c2341e192.json"
  - ".sqlx/query-896b6aa18d1cbdf28df4b24758813d0327649d0b807a60928142de0d6a2ce5e8.json"
  - "crates/email_db_client/src/contacts/get.rs"
severity: user-facing
source: backfilled
---

# fix(email): scope contact lookup to link_id in link_has_any_message_with

[#5073](https://github.com/macro-inc/macro/pull/5073), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`link_has_any_message_with` filtered `email_contacts` by `LOWER(email_address)` alone, without constraining `link_id`. Since `idx_email_contacts_link_id_lower_email` leads with `link_id`, the planner couldn't use it and fell back to a full seq scan over `email_contacts` (~236k rows filtered to find ~3) on every call.

This showed up in RDS Performance Insights as heavy `IPC:BufferIO` / `LWLock:BufferMapping` waits — the scan drags the whole contacts table through the buffer pool while concurrent sessions pile up on the same pages.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
