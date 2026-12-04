---
pr: 3104
title: "fix[email digest]: truncate long messages"
date: 2026-05-06
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/src/lib.rs"
severity: user-facing
source: enriched
---

# fix[email digest]: truncate long messages

[#3104](https://github.com/macro-inc/macro/pull/3104), merged 2026-05-06.

## Symptom

A long notification body could dominate an email digest entry.

## Root cause

`NotifPreview` took the formatted notification body without a length limit.

## Fix

`rust/cloud-storage/email_formatting/src/lib.rs` passes the body through
`truncate_body`. It limits the preview to 500 characters, backs up to a word boundary
when available, and adds an ellipsis.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
