---
pr: 7203
title: "fix(agents): a private agent's channel watches its session, not steers it"
date: 2026-10-02
area: "agents"
crates:
  - "agent_session"
  - "entity_access"
paths:
  - ".sqlx/query-6bf4a202d18927cb11bbc49cd3c8afee35cb36bda2e7aa621316f36a6b62873e.json"
  - "crates/agent_session/src/domain/sharing.rs"
  - "crates/agent_session/src/domain/sharing/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/sharing/test.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/entity_access/src/outbound/pg_access_repo/queries/agent_session_access.rs"
severity: user-facing
source: backfilled
---

# fix(agents): a private agent's channel watches its session, not steers it

[#7203](https://github.com/macro-inc/macro/pull/7203), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A session opened by `@`-mentioning a bot in a channel gave that channel **Edit**, so any member could steer the session through `/control`. That includes a user's private agent, which nobody but its owner can start.

Now the originating channel gets:

| Bot | Channel grant |
|---|---|
| Private agent (`bots.owner_user_id` set) | **View**: members can open and follow the session; `/control` and queue edits are refused |
| Team agent | Edit (unchanged) |
| System bots (`@cursor`, `@claude`, `@macro`, `@codex`, `@coder`) | Edit (unchanged); they have no `bots` row |

- Policy: `originating_channel_access` in `agent_session::domain::sharing`.
- Adapter: `PgAgentSessionRepo::create` reads the bot's owner in the create transaction and writes the grant that the policy returns.

## How it was found

_not recorded_

## Prevention

- New `the_originating_channel_steers_only_shared_agents_sessions` (Postgres): private → view, team → edit, `CURSOR_BOT_ID` → edit.
- Domain unit tests for `originating_channel_access`.
- Two existing grant tests updated. They use `create_test_bot`, which is a private agent.
- `cargo test -p agent_session --all-features`: 321 passed. Offline `cargo check`, `cargo fmt --check`, clippy, `cargo x deps --check` and `kafka-topics --check` are clean.

## Prior art

_not recorded_
