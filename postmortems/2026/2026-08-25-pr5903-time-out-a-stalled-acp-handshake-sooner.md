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
source: backfilled
---

# fix(agent_session): time out a stalled ACP handshake sooner

[#5903](https://github.com/macro-inc/macro/pull/5903), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR was originally opened against a `deliver_action` with no timeout at all — a stuck ACP handshake (`AcpReady` never arrives, or `initialize`/`session/new` never answered) hung the caller (and the HTTP control endpoint behind it) forever, showing as a permanently stuck "Waking the agent's sandbox…" on the frontend.

**While this PR was open, #5819 merged an independent, more thorough fix for the same root problem**: `SessionActor` now carries its own `handshake_deadline` (60s) and self-terminates a stalled handshake via `CloseReason::HandshakeTimedOut`, completing every queued command with an error. So `deliver_action` is no longer literally unbounded — a caller now waits at most 60s, not forever.

What's left after rebasing onto that:
- The caller still had to sit through the actor's *entire* internal 60s deadline before finding out, with no way to give up sooner.
- The actor kept running (holding its connector/transport) until it hit that same 60s deadline on its own, rather than being told to stop as soon as the caller gave up.

This PR now adds a 30s `HANDSHAKE_TIMEOUT` around `deliver_action`'s wait. On elapse, it actively stops the actor via the same `begin_stop`/`wait_stopped` path `close_session` already uses (rather than reinventing anything), then returns `Disconnected`. Net effect: worst case caller wait is halved, and a stuck actor is torn down the moment its caller gives up instead of lingering for the rest of its own deadline.

## How it was found

_not recorded_

## Prevention

- [x] `cargo test -p agent_session` — 105 passed, including `a_command_stuck_behind_a_stalled_handshake_times_out_as_disconnected` (stalled handshake times out well before the actor's own 60s deadline, and its connector is released — verified via `active.commands.is_none()`, the same signal `close_session` relies on)
- [x] `cargo clippy -p agent_session -p agent_harness --all-targets`
- [x] `cargo fmt`

## Prior art

_not recorded_
