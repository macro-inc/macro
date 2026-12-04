---
pr: 9765
title: "fix(whatsapp): stop a group added as its first message arrives waiting"
date: 2026-11-05
area: "whatsapp"
crates:
  - "whatsapp_linked"
paths:
  - ".sqlx/query-990ea172a3128ea9d1903fca9f4ca7b492e3258523a9dc3a9477a49c8c3cc463.json"
  - "crates/whatsapp_linked/AGENTS.md"
  - "crates/whatsapp_linked/src/outbound/pg/adoptions.rs"
  - "crates/whatsapp_linked/src/outbound/pg/test/concurrency.rs"
severity: user-facing
source: backfilled
---

# fix(whatsapp): stop a group added as its first message arrives waiting

[#9765](https://github.com/macro-inc/macro/pull/9765), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

`backfill_waits_for_an_offline_phone_and_never_duplicates_live_messages` failed PR test jobs at about 3% on CI. Every failure shows the same state: the chat has an anchor, and the group is stuck in `waiting_for_message`.

This is a product race, not a test problem. Adding a group decides its backfill state from whether the chat list has an anchor, and a chat-list update moves waiting groups to `waiting_for_phone`. Both held the account row in share mode, so when they overlapped neither saw the other's uncommitted write. A group added just as its first message arrived showed as waiting for a message until the next one came, even though one already had.

## Fix

`add` now takes the account row `FOR NO KEY UPDATE`, which conflicts with the replica's share-mode fence, so the two run one after the other:

```
update commits first  ->  add's INSERT sees the anchor          ->  waiting_for_phone
add commits first     ->  update's UPDATE sees the new group    ->  waiting_for_phone
```

`begin_lookup` already takes this lock on the same row. Every other path takes the account before chat rows or never takes the account, so this adds no lock cycle. Other work on the account waits for the add's short transaction.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
