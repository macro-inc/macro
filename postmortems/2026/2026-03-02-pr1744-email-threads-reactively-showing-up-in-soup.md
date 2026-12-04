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
source: enriched
---

# fix(emails): email threads reactively showing up in soup

[#1744](https://github.com/macro-inc/macro/pull/1744), merged 2026-03-02.

## Symptom

New email threads did not appear reactively in Soup.

## Root cause

The notification handler in `soup-view.tsx` invalidated the list without refetching the item, and `upsert_message.rs` emitted an email entity with a message ID.

## Fix

The inbox sync publisher now emits an `EmailThread` entity with its thread ID. The Soup handler consumes that notification and calls `refetchSoupEntity` to fetch the new row.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
