---
pr: 7914
title: "fix(email): purge deleted mailboxes in bounded batches"
date: 2026-10-14
area: "email"
crates:
  - "email_db_client"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-0fb4770d4efebb0884648f05d96d18b872a3f2d9bb9282605d1a42232ad66f25.json"
  - ".sqlx/query-1737b467f32485d1c1bbb1bc9e4bec8d2e8d0f4df724c29e243281f376d40c3d.json"
  - ".sqlx/query-18f484857d5b6d140bfe2e78fce5632c78c630fddf249f0d53261e601969889b.json"
  - ".sqlx/query-2c338c2ef57859ba1e52826a8f3a6f88eb6a033d8a654cae8d2d8c6171caa92f.json"
  - ".sqlx/query-34c23bace03122ae7b210604dd7b780a517764af6add91391add20a506ae8df3.json"
  - ".sqlx/query-4ed916398df41da55ee3c7f8f3c2bef8873244b3ec8719db7c6f5ca6884497bf.json"
  - ".sqlx/query-5ac51156caa0acb7799e831ee5bd997fba3d4931b47d83a3568fc2ae6cb6c72f.json"
  - ".sqlx/query-5daaed9025e5104c8d6888ce6892f5b170025d006a5d2c965b73760825a9d7cf.json"
  - ".sqlx/query-6292ff5634441f63f6211453d0243ace417ab20d63c98c2c2dc1f24c4ae44c25.json"
  - ".sqlx/query-642ef618920627da606566be75196fde0dcc1fbd79953eb9792a7e0de4af83f7.json"
  - ".sqlx/query-6755a6c598094aa312f912730751afa0e82b15ec2d74bca911e8e617a51c1534.json"
  - ".sqlx/query-9ffed25f4e006eb1bd06d834743632fc08829762b7105fdadd7268b32a11c19b.json"
  - ".sqlx/query-aa2d7beef1886fc3dd36f7af190686722b0a43bce9e9c47e1b8d96c7ecc22a66.json"
  - ".sqlx/query-b030f985dbefdf6ad8028094394968842d9cfcc9401ac8f915564b531bef29c5.json"
  - ".sqlx/query-b122972e4f1bc3551f1a6e430087d03eae249966b4fb5727a12510d03ae4bbdf.json"
  - ".sqlx/query-bf5169741be9bd205bf19efbd3065fd19067315a06be6a199db041f748e41c5d.json"
  - ".sqlx/query-c38ec3118465613ec5abbcbad8bb372a53489255d52806c857dd0a707f057749.json"
  - ".sqlx/query-d28d9b6369040ce97cb2f8a6111eb4c90e27c898275a2407bdc86096067f7670.json"
  - ".sqlx/query-d350f57aa94a8db9b4db04d51cd4e350e919ee5484e2f6a7270366e79a336afc.json"
  - ".sqlx/query-d5425557288adba8f620aa402056f9642ca989044c436936e6f75d16231b97d2.json"
  - ".sqlx/query-e7f15ca0310d43cb4d85b86c938d19c10e04d8f8624ab1f7651f448ea2e6fa81.json"
  - ".sqlx/query-f5cb86aaf6e3eda9e35c3733206072b3dd1dd26718305bec2e6888634458f206.json"
  - "crates/email_db_client/fixtures/purge_link.sql"
  - "crates/email_db_client/src/links/delete.rs"
  - "crates/email_db_client/src/links/delete/test.rs"
  - "crates/email_db_client/src/links/insert.rs"
  - "crates/email_db_client/src/links/update.rs"
  - "crates/macro_db_client/migrations/20261012153820_email_links_deleting_at.down.sql"
  - "crates/macro_db_client/migrations/20261012153820_email_links_deleting_at.up.sql"
  - "services/email_service/src/pubsub/link_manager/process.rs"
severity: user-facing
source: enriched
---

# fix(email): purge deleted mailboxes in bounded batches

[#7914](https://github.com/macro-inc/macro/pull/7914), merged 2026-10-14.

## Symptom

Mailbox deletion could run for minutes, generate WAL bursts, and block reauthentication behind a mailbox row lock.

## Root cause

Deleting an `email_links` row cascaded through all associated mailbox data in one transaction.

## Fix

The deletion worker marks the link as deleting before purging dependent data in bounded transactions. `email_db_client/src/links/delete.rs` implements the incremental purge.

## How it was found

Production database measurements showed long deletes, checkpoint pressure, and reauthentication waiting on the mailbox lock.

## Prevention

`crates/email_db_client/src/links/delete/test.rs` exercises mailbox purge with fixtures for the removed mailbox and an unrelated mailbox.

## Prior art

None found.
