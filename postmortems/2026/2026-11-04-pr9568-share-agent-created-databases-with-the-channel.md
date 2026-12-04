---
pr: 9568
title: "fix(databases): share agent-created databases with the channel they were made in"
date: 2026-11-04
area: "databases"
crates:
  - "databases"
paths:
  - "crates/databases/AGENTS.md"
  - "crates/databases/src/domain/duplicate.rs"
  - "crates/databases/src/domain/entity_mutation.rs"
  - "crates/databases/src/domain/service/duplicate.rs"
  - "crates/databases/src/domain/service/test/duplicate.rs"
  - "crates/databases/src/inbound/axum_router.rs"
  - "crates/databases/src/inbound/axum_router/duplicate.rs"
  - "crates/databases/src/inbound/axum_router/test.rs"
  - "crates/databases/src/inbound/axum_router/test/fakes.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/duplicate.rs"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(databases): share agent-created databases with the channel they were made in

[#9568](https://github.com/macro-inc/macro/pull/9568), merged 2026-11-04.

## Symptom

A channel could see No Access for a database created or duplicated by its agent.

## Root cause

The database routes recorded only the user's identity, but channel delivery checks that the creation is attributed to the bot.

## Fix

Pass SDK agent attribution through both database routes and `DatabaseDuplicateService::duplicate_database`. Record the bot on creation activity so channel delivery can share the result.

## How it was found

_not recorded_

## Prevention

Cover agent and user tokens in `crates/databases/src/inbound/axum_router/test.rs` and duplicate attribution in `crates/databases/src/domain/service/test/duplicate.rs`.

## Prior art

- [#9325](https://github.com/macro-inc/macro/pull/9325): used the same SDK attribution mechanism for form creation.
