---
pr: 5903
title: "fix(agent_session): time out a stalled ACP handshake sooner"
date: 2026-08-25
area: "agent_session"
crates:
  - "agent_session"
paths:
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(agent_session): time out a stalled ACP handshake sooner

[#5903](https://github.com/macro-inc/macro/pull/5903), merged 2026-08-25.

## Symptom

An agent sandbox could remain on its waking screen for the actor's full 60-second handshake deadline.

## Root cause

`deliver_action` relied on the actor's deadline while commands were queued behind a stalled ACP handshake.

## Fix

Bound the caller's wait to 30 seconds in `agent_session/src/domain/service.rs`. On timeout, stop the actor through the existing stop path and return `Disconnected`.

## How it was found

_not recorded_

## Prevention

Added a stalled-handshake timeout case in `agent_session/src/domain/service/test.rs`.

## Prior art

- [#5819](https://github.com/macro-inc/macro/pull/5819): Added the actor's own handshake deadline and failed commands queued behind it.
