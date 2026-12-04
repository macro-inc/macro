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
source: backfilled
---

# fix(email): write an Outlook folder discovery in a few statements

[#12869](https://github.com/macro-inc/macro/pull/12869), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Outlook folder discovery (`commit_catalog_lease`) commits under the mailbox's `email_links` row lock, which every change-notification webhook and sync write of the mailbox waits on, the webhook for at most 5 s. It reset `catalog_generation` on every folder row and then wrote two statements per folder. On mailboxes with 1,600 to 3,100 folders, production traces showed the commit holding the row 1-15 s (median about 5 s) after the Graph listing, and discovery runs every few minutes there, so webhooks for those mailboxes kept timing out.

## Fix

- The listed folders are upserted with one `INSERT ... SELECT FROM unnest(...)` and their streams with one more, instead of two statements per folder. A folder whose parent, name, role, deletion and item count are unchanged is not rewritten (`ON CONFLICT ... DO UPDATE ... WHERE ... IS DISTINCT FROM`); before, each discovery wrote every folder row twice.
- A folder Graph listed twice keeps its last listing, as the per-folder writes did: one statement cannot upsert a row twice.
- Folders the discovery did not list are found by reading the mailbox's live folders and comparing them with the listing, then retired by primary key. This replaces the reset of every row's `catalog_generation` before the writes, which only existed so the old `catalog_generation <> fence` test could find them. `catalog_generation` is now written only when a folder is added or changes; nothing else reads it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
