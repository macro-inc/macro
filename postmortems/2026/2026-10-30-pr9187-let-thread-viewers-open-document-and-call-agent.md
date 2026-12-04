---
pr: 9187
title: "fix(soup): let thread viewers open document and call agent sessions"
date: 2026-10-30
area: "soup"
crates:
  - "soup"
paths:
  - "crates/soup/AGENTS.md"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session.rs"
  - "crates/soup/src/outbound/pg_soup_repo/agent_session/test.rs"
severity: user-facing
source: backfilled
---

# fix(soup): let thread viewers open document and call agent sessions

[#9187](https://github.com/macro-inc/macro/pull/9187), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

When someone @mentions the agent in a document or task comment thread that already has a session, their prompt joins the existing session, which belongs to whoever started it. The inline chip and the session's REST read both let thread viewers in, because `entity_access` gives an agent session the access of the document or call its thread belongs to. Clicking **Open Session** also loads the log through GraphQL `user.agentSession`, and that only checked grants on the session itself. So everyone except the session owner, including the person whose message joined the session, got "You don't have access to this agent session".

Channel threads were not affected: a session started from a channel message stores a grant for the channel.

MACRO-01a1884f-1175-764c-9446-334b283131ff
Task: https://macro.com/app/task/01a1884f-1175-764c-9446-334b283131ff

## Fix

- Soup now also accepts the viewer's grant on the document or call of the session's live thread, for any agent session a query names by id. This applies to an `Id` literal in `cursor_soup`, which is the path GraphQL `user.agentSession`, its `log`, and `agentSessionLogAppended` take, and to `by_ids`. It's the same parent inheritance `entity_access` applies, checked against the stored grants Soup already uses for documents.
- Broad lists (Home, Recent, Agents) still use grants on the session only, so sessions from every document a user can see don't flood them.
- Updated `crates/soup/AGENTS.md`.

Decisions made without review:
- **Read access instead of new grants.** I widened read access rather than writing a grant for each person who joins a session. This also covers thread viewers who never prompted, and it matches what the chip already shows.
- **Same limit as Soup's document lookups.** A document reachable only through a link share isn't covered here either, because Soup's document lookups don't cover that case today.

## How it was found

_not recorded_

## Prevention

- `cargo test -p soup --features outbound agent_session` passes, including a new regression test covering document and call parents. It checks a named cursor query and a `by_ids` lookup, that broad lists still exclude the session, and that a deleted thread removes the inherited access. The test failed before the fix.
- Not checked in a browser: reproducing this needs a live agent run in a document thread involving two users, and the frontend is unchanged.

Macro task: MACRO-4330

## Prior art

_not recorded_
