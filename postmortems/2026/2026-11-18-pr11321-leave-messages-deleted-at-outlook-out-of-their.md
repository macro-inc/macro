---
pr: 11321
title: "fix(email): leave messages deleted at Outlook out of their thread"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "web"
paths:
  - ".sqlx/query-2fc50b95d8c8eb0447d4a1285c9b90b4042d92545bde3c899169c1b21bf761c4.json"
  - ".sqlx/query-3663b97b84bf072aaf7d59d5a80d11d7be41bebfba41bed25fb73565737da56e.json"
  - ".sqlx/query-65534e2c228491519d074a22ad62454a831e54f54cd77a582dc1f8d386103706.json"
  - ".sqlx/query-deb6a2dcd44c1eaaf0954518a9899217c8edb68802d09abb4e143cbfd635c40f.json"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/sync-provider.spec.ts"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email_db_client/src/messages/get_parsed.rs"
  - "crates/email_db_client/src/messages/test.rs"
  - "crates/email_db_client/src/user_history.rs"
  - "crates/email_db_client/src/user_history/test.rs"
  - "docs/design/outlook-email-support.md"
severity: user-facing
source: enriched
---

# fix(email): leave messages deleted at Outlook out of their thread

[#11321](https://github.com/macro-inc/macro/pull/11321), merged 2026-11-18.

## Symptom

A message deleted at Outlook could remain visible in its email thread and search summary.

## Root cause

The ingest retained a `provider_missing` tombstone. The affected thread reads filtered those rows only for drafts.

## Fix

`messages_by_thread_id_paginated`, `get_paginated_parsed_messages_by_thread_id`, and `get_thread_summary_info` exclude every provider-missing message. The ingestion tombstone remains recoverable.

## How it was found

The Outlook provider-delete browser case failed on main and was tracked as a known bug.

## Prevention

`apps/web/tests/email-e2e/sync-provider.spec.ts` enables the Outlook case. `crates/email_db_client/src/messages/test.rs` and `src/user_history/test.rs` cover thread and summary filtering.

## Prior art

- [#8795](https://github.com/macro-inc/macro/pull/8795): Hid provider-missing drafts from thread views.
