---
pr: 12869
title: "fix(email): write an Outlook folder discovery in a few statements"
date: 2026-12-01
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-1547e3cd79ca993c3400ec7eebfb466d9d8806540b9b39b872bfba5995724cd7.json"
  - ".sqlx/query-3654cd78efb3304d882273390e3c394c5801cb0bac556973e1e77d403b18a2be.json"
  - ".sqlx/query-3b0013dae119095e14a69e8b910725dbd714887029baf5cabe9b7bc7c10d05c3.json"
  - ".sqlx/query-a36f92b9a6576d9c24986da28ba3de182f3dcfd9e91b625a243a8d86b80a686c.json"
  - ".sqlx/query-e838a931259b506635c428da6490e56cba888b8cc0c958412f7b0c0a9f659f88.json"
  - ".sqlx/query-eb6bd9a07e321715c6130329d4b9317b1f329f2e86a3a1882035901b43150a09.json"
  - ".sqlx/query-f5184f2f538d62cd9ec28692c88c2eeb9f2c84c6018b3391a8d57fe3327ec4f0.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
severity: user-facing
source: enriched
---

# fix(email): write an Outlook folder discovery in a few statements

[#12869](https://github.com/macro-inc/macro/pull/12869), merged 2026-12-01.

## Symptom

Outlook folder discovery could hold the mailbox lock long enough for incoming webhooks to time out.

## Root cause

`commit_catalog_lease` reset folder generation values and then ran two statements per folder under the same `email_links` row lock.

## Fix

`mailbox_pg/catalog.rs` batches folder and stream writes, skips unchanged rows, and retires folders absent from the listing. The statement count stays bounded as folder count grows.

## How it was found

Production traces showed catalog commits holding the lock one to fifteen seconds on mailboxes with large folder lists.

## Prevention

`crates/email/src/outbound/mailbox_pg/test.rs` adds `rediscovery_rewrites_only_changed_folders_and_retires_unlisted_ones`.

## Prior art

None found.
