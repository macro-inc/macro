---
pr: 13656
title: "fix(agent_session): wait out a handshake the session actor still allows"
date: 2026-12-04
area: "agent_session"
crates:
  - "agent_session_core"
paths:
  - "crates/ai/sessions/agent_session/core/AGENTS.md"
  - "crates/ai/sessions/agent_session/core/src/service.rs"
  - "crates/ai/sessions/agent_session/core/src/service/presentation.rs"
  - "crates/ai/sessions/agent_session/core/src/service/test.rs"
  - "crates/ai/sessions/agent_session/core/src/session/actors.rs"
severity: user-facing
source: written
---

# fix(agent_session): wait out a handshake the session actor still allows

[#13656](https://github.com/macro-inc/macro/pull/13656).

## Symptom

Agents run on customers' own computers by `macrod` showed "Session
disconnected" on their first prompt, which stayed queued. Their agents took
30 to 55 s to answer `session/new`.

## Root cause

`deliver_action` gave up on a queued command after 30 s whatever the runtime
was doing, and stopped the session. #5903 set that bound for a runtime that
never comes up, but it also cut short handshakes under way that the actor
allows 60 s (`HANDSHAKE_TIMEOUT` in `session/actors.rs`), so a slow agent's
session was stopped seconds before it opened.

## Fix

The actor publishes its handshake deadline while a handshake is under way,
including while another session on its connection runs `initialize` and until
the session takes up its result. The caller still gives up after 30 s when
none is, and otherwise waits until 5 s past the actor's deadline, following a
later one from a reload. A handshake that ends stays published until the actor
has persisted the session and delivered what waited on it. The command span
records which wait ran out.

## How it was found

Reports of agents on customers' computers that never answered, traced in
production: the handshake span of a session still in `session/new` ended in an
error at 30 s, when the command's wait ran out. Review of the first version
found the deadline cleared as soon as the agent answered, before the session was
persisted and the prompt delivered. A second review found the same gap between
a shared `initialize` finishing and the waiting session taking it up.

## Prevention

Tests on paused time in `service/test.rs`: a 45 s `session/new` delivers the
prompt waiting on it, a handshake that never finishes fails at the actor's
deadline and not before, a runtime that never comes up still fails within
30 s, a session behind another session's `initialize` publishes its
deadline, a caller whose handshake ends a second before its first wait runs
out still gets its reply when the batch that follows is held past it, and an
actor stopping mid-handshake withdraws its deadline before persisting its
disconnect. The `crates/ai/sessions/agent_session/core/AGENTS.md` gotcha says
never to bound a caller's wait on a handshake below the actor's.

## Prior art

- [#5903](https://github.com/macro-inc/macro/pull/5903): bounded the caller's
  wait to 30 s for a stalled handshake; this keeps that bound for a runtime
  that never comes up.
- [#5819](https://github.com/macro-inc/macro/pull/5819): added the actor's own
  handshake deadline, which fails commands queued behind it.
