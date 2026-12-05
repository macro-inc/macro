---
pr: 8462
title: "fix(email): finish Gmail draft moves while Outlook writes are off"
date: 2026-10-21
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - ".sqlx/query-f5cb1e774ef1e84193928d9f704a3a5397934cdb3cb04092a4a6fded05970b9b.json"
  - "crates/email/src/domain/draft_transfer.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
severity: user-facing
source: enriched
---

# fix(email): finish Gmail draft moves while Outlook writes are off

[#8462](https://github.com/macro-inc/macro/pull/8462), merged 2026-10-21.

## Symptom

Moving a draft between Gmail inboxes could leave the copy pending indefinitely and prevent send or schedule.

## Root cause

The email pubsub worker started `run_transfers` only when Outlook writes were enabled. Transfer retries also went through the terminal update path and advanced the revision.

## Fix

Always run draft retirement and gate just the Outlook provider operations on the writes flag. Change `email_pg_repo/draft_transfer.rs` so retry releases the claimed row without advancing the revision.

## How it was found

A local Gmail-to-Gmail move stayed in cleanup with Outlook writes disabled, and its send returned HTTP 400.

## Prevention

Add paused-Outlook and successful Gmail retirement coverage in `crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs`.

## Prior art

None found.
