---
pr: 13381
title: "fix(email): finish Trash, Spam and draft deletes after the request is dropped"
date: 2026-12-03
area: "email"
crates:
  - "graphql_email"
paths:
  - "Cargo.lock"
  - "crates/graphql_email/AGENTS.md"
  - "crates/graphql_email/Cargo.toml"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/folders.rs"
  - "crates/graphql_email/src/mutation/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): finish Trash, Spam and draft deletes after the request is dropped

[#13381](https://github.com/macro-inc/macro/pull/13381), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`set_folder_states` and `delete_email_draft` now run their service work on a spawned task and wait for it, through a new `run_on_own_task` helper in `graphql_email`'s mutation module. Once DSS has the request, a dropped connection can't cancel the write, for Gmail and Outlook alike.

- This follows the helper that Drive's folder trash and purge already use (`services/document_storage_service/src/service/entity_mutation.rs`), and the projects crate's delete.
- The spawned task carries the request's span and the agent correlation context, because the email domain records the agent session and routine on the actions it writes.
- A panic in the task is resumed, so it unwinds the request as it did when the write ran inline. Only a task cancelled at shutdown becomes a failed write, with the same `INTERNAL` code as other failed writes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
