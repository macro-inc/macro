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
source: enriched
---

# fix(whatsapp): stop a group added as its first message arrives waiting

[#9765](https://github.com/macro-inc/macro/pull/9765), merged 2026-11-05.

## Symptom

Adding a WhatsApp group as its first message arrived could leave it waiting for a message until another one came.

## Root cause

The add and chat-list update transactions both held share locks on the account row. Each could miss the other's uncommitted write.

## Fix

Take a conflicting account row lock during add. This serializes add and update so either the add sees the anchor or the update sees the new group.

## How it was found

An intermittent CI failure showed a group stuck in `waiting_for_message` despite a recorded anchor.

## Prevention

Add a deterministic contention regression in `crates/whatsapp_linked/src/outbound/pg/test/concurrency.rs`.

## Prior art

- [#9250](https://github.com/macro-inc/macro/pull/9250): previously changed the linked chat history backfill flow.
