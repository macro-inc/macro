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
source: backfilled
---

# fix(whatsapp): stop a group added during its first message waiting forever

[#9776](https://github.com/macro-inc/macro/pull/9776), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

`whatsapp_e2e::test::backfill_waits_for_an_offline_phone_and_never_duplicates_live_messages` intermittently timed out with the chat stuck at `waiting_for_message`.

The test sends a group message and adds the group straight away. Two read-committed transactions ran at the same time:

```
replica: update_chats_in                 DSS: adopt
  upsert whatsapp_chat.anchor  ─┐
                                │          INSERT external_chat
                                │            CASE anchor exists? → no (uncommitted)
                                │            → 'waiting_for_message'
  UPDATE external_chat         │
    SET 'waiting_for_phone'    │
    → 0 rows (insert uncommitted)
  COMMIT                       ─┘          COMMIT
```

Each transaction missed the other's write, so the group never became importable. In production this can leave a group added during its first message stuck the same way.

## Fix

- `chats::lock_anchors_in` takes a per-user advisory lock. `update_chats_in` takes it before writing anchors, and `adopt` takes it after the account row. Both paths lock the account row first, so the two locks are always taken in the same order.
- New test `concurrency::adding_a_group_waits_for_its_first_message_in_flight` holds an anchor update open and checks that adding the group waits for it, then ends up `waiting_for_phone`. Without the fix the add returns immediately and the group stays `waiting_for_message`.
- `deny.toml` ignores RUSTSEC-2026-0441. The advisory is new and says `pin-utils` is unmaintained (it isn't unsound). It arrives through the AWS smithy crates, none of which has a release without it, and it fails cargo-deny on every PR that touches a Cargo.toml.

MACRO-4608

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
