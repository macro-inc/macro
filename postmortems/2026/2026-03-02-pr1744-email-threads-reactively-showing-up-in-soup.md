---
pr: 1744
title: "fix(emails): email threads reactively showing up in soup"
date: 2026-03-02
area: "emails"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
  - "rust/cloud-storage/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "rust/rust-toolchain.toml"
severity: user-facing
source: backfilled
---

# fix(emails): email threads reactively showing up in soup

[#1744](https://github.com/macro-inc/macro/pull/1744), merged 2026-03-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two issues that were preventing new emails from showing up in soup:

1. We were invalidating soup on a new email notification but not optimistically refetching / inserting
2. The new_email notification was being sent for entity_type = 'email' not entity_type = 'emailThread'

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
