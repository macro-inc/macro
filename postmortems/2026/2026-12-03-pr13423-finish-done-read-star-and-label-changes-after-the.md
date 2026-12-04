---
pr: 13423
title: "fix(email): finish Done, read, star and label changes after the request is dropped"
date: 2026-12-03
area: "email"
crates:
  - "graphql_email"
paths:
  - "crates/graphql_email/AGENTS.md"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/test.rs"
severity: user-facing
source: enriched
---

# fix(email): finish Done, read, star and label changes after the request is dropped

[#13423](https://github.com/macro-inc/macro/pull/13423), merged 2026-12-03.

## Symptom

Closing Mail or losing the connection mid-request could lose a thread change. Gmail could also later revert a Done or label change that had appeared locally.

## Root cause

The GraphQL resolver ran writes inline, so cancellation could interrupt them before commit or between staging a Gmail change and enqueuing it.

## Fix

Run the affected read, Done, star, trash, spam, and label mutations on their own task in `graphql_email/src/mutation.rs`. Keep response rebuilding in the request so the write can finish after the caller disconnects.

## How it was found

_not recorded_

## Prevention

Update `crates/graphql_email/src/mutation/test.rs` for detached mutation execution.

## Prior art

- [#13381](https://github.com/macro-inc/macro/pull/13381): It moved folder writes and draft deletion to the same detached execution helper.
