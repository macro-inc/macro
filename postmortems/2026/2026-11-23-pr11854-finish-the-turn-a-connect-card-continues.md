---
pr: 11854
title: "fix(agent_harness): finish the turn a connect card continues"
date: 2026-11-23
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_session"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/app_connections.rs"
  - "crates/agent_harness/src/domain/queue.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/test/notifications.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/action_history.rs"
  - "crates/agent_session/src/domain/action_history/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent_harness): finish the turn a connect card continues

[#11854](https://github.com/macro-inc/macro/pull/11854), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Continuing an agent session after its owner connects an app from the connect card should finish the job, not stall on an approval meant for bots.

## Fix

A wake made only of `app.connected` events, after the owner's own turn that offered those apps' connect buttons, now opens as a `Program` turn for the owner (their access, never their word); any other wake still acts for nobody. Separately, action history now reads a prompt resent after a disconnect as running, so a recovered wake is no longer resent on every reconcile.

## How it was found

_not recorded_

## Prevention

New tests, each failing before the fix: `an_app_connected_after_the_owners_turn_acts_for_the_owner`, `an_interrupted_continuation_resent_still_acts_for_the_owner` (a resend keeps the owner's access) and `a_prompt_resent_after_a_disconnect_is_running_again`. Also added: a continuation of someone else's turn, a stale button, and a mixed batch all stay `System`, plus `connect_buttons` parsing. The `agent_harness` notification tests and `agent_session` action history tests pass locally against a fresh Postgres. Not yet checked on dev; that needs this deployed.

## Prior art

_not recorded_
