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
source: backfilled
---

# fix(databases): share agent-created databases with the channel they were made in

[#9568](https://github.com/macro-inc/macro/pull/9568), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Code mode creates and duplicates databases through `POST /databases` and `POST /databases/{id}/duplicate`. Both routes recorded the creation as the user's alone (`acting_bot: None`), so the `created` activity named the person, not the bot. Channel delivery's agent-creation re-check requires `actor = bot`, so it never shared the database, and the channel saw No Access.

## Fix

- Both routes attribute the creation to the SDK token's `agent_id` (shared `agent_attribution` helper, recorded on the span), the same way `POST /forms` does (#9325). Permission checks still run as the user.
- `DatabaseDuplicateService::duplicate_database` takes the acting bot, and it now goes into the copy's `database.created` attribution. The generic entity-mutation duplicate path passes `None`, because it has no agent identity.
- Tests: router tests for create and duplicate, each with an agent SDK token and a plain user token, plus a domain test that an agent's copy is announced as the agent's creation.
- Updated `crates/databases/AGENTS.md` and `docs/agent-guide/channels.md`.

MACRO-4712

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
