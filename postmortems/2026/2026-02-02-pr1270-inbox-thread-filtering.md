---
pr: 1270
title: "fix(email-service): Inbox thread filtering"
date: 2026-02-02
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/src/threads/update.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Inbox thread filtering

[#1270](https://github.com/macro-inc/macro/pull/1270), merged 2026-02-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We shouldn't consider an email thread to be `inbox_visible` if the only messages in it with the `INBOX` label have the `SENT` label.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
