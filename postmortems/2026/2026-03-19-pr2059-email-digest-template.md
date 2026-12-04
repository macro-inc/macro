---
pr: 2059
title: "fix: email digest template"
date: 2026-03-19
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/src/lib.rs"
  - "rust/cloud-storage/email_formatting/templates/digest.html"
severity: user-facing
source: enriched
---

# fix: email digest template

[#2059](https://github.com/macro-inc/macro/pull/2059), merged 2026-03-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`rust/cloud-storage/email_formatting/src/lib.rs` passes the notification title and body to the digest as separate fields. `templates/digest.html` is revised to render the new digest layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1713](https://github.com/macro-inc/macro/pull/1713): Earlier update to the notification email template.
