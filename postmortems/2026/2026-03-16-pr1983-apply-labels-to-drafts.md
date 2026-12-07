---
pr: 1983
title: "fix(email): Apply labels to drafts"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/domain/service/thread_labels.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/archived.rs"
  - "rust/cloud-storage/email_service/src/api/email/threads/seen.rs"
severity: user-facing
source: enriched
---

# fix(email): Apply labels to drafts

[#1983](https://github.com/macro-inc/macro/pull/1983), merged 2026-03-16.

## Symptom

Trashed email threads with drafts could still appear in importance-filtered inbox results.

## Root cause

`thread_labels.rs` skipped messages with no provider ID, so local drafts did not receive the trash label.

## Fix

Seed the successful local label updates with draft IDs. In `archived.rs` and `seen.rs`, update draft state in the database while sending only messages with provider IDs to the provider API.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
