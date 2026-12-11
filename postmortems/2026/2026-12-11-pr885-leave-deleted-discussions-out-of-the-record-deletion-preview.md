---
pr: 885
title: "fix(crm): leave deleted discussions out of the record deletion preview"
date: 2026-12-11
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal/deletion.rs"
severity: internal
source: written
---

# fix(crm): leave deleted discussions out of the record deletion preview

[#885](https://github.com/macro-inc/macro-internal/pull/885).

## Symptom

Found in a dev walk. The CRM record-deletion preview said a company had 1 discussion after the only thread on it had been deleted. The person and an AI agent would both be shown that count before confirming. Not seen in production, where the deletion has no web entry point yet.

## Root cause

`discussions_of` in `crates/databases/crm/outbound/src/companies_repo/mailbox_removal/deletion.rs` counted a record when any `comms_messages` row named it. Deleting a thread soft-deletes its messages (`deleted_at`) and keeps the rows, so a record whose discussion was deleted still counted.

## Fix

Both branches of the count, companies and contacts, require a message with `deleted_at IS NULL`. A thread whose root was deleted but whose replies stay still counts. Moving a record's messages into the Trash and purging them still covers deleted messages too, so a restore brings back exactly what was there and a purge leaves nothing behind.

## How it was found

The dev walk of permanent deletion deleted a test company's discussion before deleting the company, and the preview still reported it.

## Prevention

`a_preview_counts_a_discussion_only_while_one_of_its_messages_is_left` in `crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs` soft-deletes a company's only message and expects 0 discussions, then adds a live reply and expects 1. It fails without the fix.

## Prior art

- [#6781](https://github.com/macro-inc/macro/pull/6781): notification participant queries counted soft-deleted replies; the fix filtered every query branch, as this one does.
- [#2322](https://github.com/macro-inc/macro/pull/2322): channel attachments surfaced from deleted messages until the query filtered `deleted_at`.
- [#855](https://github.com/macro-inc/macro-internal/pull/855): added the discussion count and the parked discussions beside it, which keep deleted messages on purpose.
