---
pr: 2324
title: "fix num notifications in digest"
date: 2026-04-01
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/src/lib.rs"
  - "rust/cloud-storage/email_formatting/templates/digest.html"
severity: user-facing
source: enriched
---

# fix num notifications in digest

[#2324](https://github.com/macro-inc/macro/pull/2324), merged 2026-04-01.

## Symptom

The notification count in the digest email header differed from the count in its subject.

## Root cause

`templates/digest.html` used the displayed notification collection to determine the header count, while the subject used the input total.

## Fix

`EmailDigestNotification` in `email_formatting/src/lib.rs` supplies `input_len` as `DigestTemplate.total_count`. The header uses that total for the count and for singular or plural wording.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2092](https://github.com/macro-inc/macro/pull/2092): Earlier correction to plural wording in the digest template.
