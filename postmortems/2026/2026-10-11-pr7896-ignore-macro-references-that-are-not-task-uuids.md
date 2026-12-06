---
pr: 7896
title: "fix(github): ignore MACRO- references that are not task UUIDs"
date: 2026-10-11
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/domain/models/sync.rs"
  - "crates/github/src/domain/models/test.rs"
severity: user-facing
source: enriched
---

# fix(github): ignore MACRO- references that are not task UUIDs

[#7896](https://github.com/macro-inc/macro/pull/7896), merged 2026-10-11.

## Symptom

Integration webhook processing emitted repeated document-not-found errors for ordinary organization and team task references.

## Root cause

In `github/src/domain/models/sync.rs`, `MacroTaskId::extract_from_text` accepted base58 strings even when they decoded to values without a valid UUID variant and version.

## Fix

Validate the decoded UUID before emitting a legacy task reference. Keep the separate team-task reference parser active.

## How it was found

Webhook logs showed repeated missing-document errors for low-valued IDs, which were traced back to ordinary references mistakenly parsed as short UUIDs.

## Prevention

Add extraction cases for UUIDv7, invalid UUIDs, organization URLs, and team task numbers in `crates/github/src/domain/models/test.rs`.

## Prior art

- [#5326](https://github.com/macro-inc/macro/pull/5326): Earlier team task association handling whose references must still be recognized.
