---
pr: 9776
title: "fix(whatsapp): stop a group added during its first message waiting forever"
date: 2026-11-05
area: "whatsapp"
crates:
  - "whatsapp_linked"
paths:
  - ".sqlx/query-e33ab34f74a21214d5216ec07070bf758a2e65d732242f31e58a11c7470f7ef7.json"
  - "crates/whatsapp_linked/AGENTS.md"
  - "crates/whatsapp_linked/Cargo.toml"
  - "crates/whatsapp_linked/src/outbound/pg/adoptions.rs"
  - "crates/whatsapp_linked/src/outbound/pg/chats.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/concurrency.rs"
  - "deny.toml"
severity: user-facing
source: enriched
---

# fix(whatsapp): stop a group added during its first message waiting forever

[#9776](https://github.com/macro-inc/macro/pull/9776), merged 2026-11-05.

## Symptom

An imported group could remain stuck at `waiting_for_message` when added during its first incoming message.

## Root cause

The anchor writer and adoption ran as separate read-committed transactions. Each could check state before the other's write became visible.

## Fix

`chats::lock_anchors_in` serializes anchor writes and chat adoption for the same user. Both paths take the lock in the same order.

## How it was found

The offline-phone backfill end-to-end test intermittently timed out at `waiting_for_message`.

## Prevention

`whatsapp_linked/src/outbound/pg/test/concurrency.rs` covers the overlapping writes.

## Prior art

- [#9765](https://github.com/macro-inc/macro/pull/9765): Earlier fix for a group added during its first message.
