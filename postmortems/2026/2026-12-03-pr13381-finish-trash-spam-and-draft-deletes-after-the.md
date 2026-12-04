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
source: enriched
---

# fix(email): finish Trash, Spam and draft deletes after the request is dropped

[#13381](https://github.com/macro-inc/macro/pull/13381), merged 2026-12-03.

## Symptom

Closing a tab during a direct Mail Trash, Junk, or draft-delete request could leave the
write undone. A Gmail thread could also return from Trash once its pending local labels
expired.

## Root cause

Dropping the GraphQL resolver cancelled inline service work, including at the await
between applying local labels and enqueuing the provider write.

## Fix

`crates/graphql_email/src/mutation.rs` adds `run_on_own_task` for the bulk folder-state
and draft-delete service operations. The task retains tracing and agent context and
finishes after the client disconnects, while the response reload remains tied to the
request.

## How it was found

The issue was reported while the folder-state mutation took more than ten seconds in
development.

## Prevention

`crates/graphql_email/src/mutation/test.rs` uses a write gate to exercise mutations that
continue after the request is dropped.

## Prior art

None found.
