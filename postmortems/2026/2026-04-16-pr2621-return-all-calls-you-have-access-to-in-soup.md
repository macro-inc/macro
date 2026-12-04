---
pr: 2621
title: "fix(call): return all calls you have access to in soup"
date: 2026-04-16
area: "call"
crates: []
paths:
  - "rust/cloud-storage/call/.sqlx/query-ff145480985a4aa38e3b7c9394dfb9eb8724cdab4a668bc88f1d5fdcae4fa689.json"
  - "rust/cloud-storage/call/fixtures/call_repo.sql"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(call): return all calls you have access to in soup

[#2621](https://github.com/macro-inc/macro/pull/2621), merged 2026-04-16.

## Symptom

Soup omitted active and archived calls from channels the user belonged to if the user had never joined those calls.

## Root cause

The queries in `rust/cloud-storage/call/src/outbound/pg_call_repo.rs` used call participant and call record participant rows to determine visibility.

## Fix

The active and archived call queries now check current channel membership. This includes calls a channel member can access without having attended them.

## How it was found

_not recorded_

## Prevention

`call/src/outbound/pg_call_repo/test.rs` adds `get_call_records_by_user_includes_channel_member_not_in_call` using an expanded `call/fixtures/call_repo.sql`.

## Prior art

None found.
