---
pr: 2092
title: "fix: adjust plural in email digest"
date: 2026-03-20
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/templates/digest.html"
severity: user-facing
source: enriched
---

# fix: adjust plural in email digest

[#2092](https://github.com/macro-inc/macro/pull/2092), merged 2026-03-20.

## Symptom

The email digest said “1 unread messages” when there was exactly one unread notification.

## Root cause

The count label in `rust/cloud-storage/email_formatting/templates/digest.html` always used the plural noun.

## Fix

Use “message” when `notifs.len()` is one. Use “messages” for other counts.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2059](https://github.com/macro-inc/macro/pull/2059): previously changed the same email digest template.
