---
pr: 12478
title: "fix(agent-sessions): decide agent-key funding in one gate"
date: 2026-12-01
area: "agent-sessions"
crates:
  - "agent_api_keys"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_inmem"
paths:
  - "Cargo.lock"
  - "crates/agent_api_keys/AGENTS.md"
  - "crates/agent_api_keys/Cargo.toml"
  - "crates/agent_api_keys/src/domain.rs"
  - "crates/agent_api_keys/src/domain/funding.rs"
  - "crates/agent_api_keys/src/domain/funding/test.rs"
  - "crates/agent_api_keys/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/admission.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_harness/src/domain/service/test/external_replies.rs"
  - "crates/agent_harness/src/domain/service/test/presentation.rs"
  - "crates/agent_harness/src/domain/service/test/quota.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/admission.rs"
  - "crates/agent_inmem/src/domain/admission/test.rs"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/compaction.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/engine.rs"
  - "crates/agent_inmem/src/outbound/local_attachments/test.rs"
  - "crates/agent_inmem/src/outbound/manager.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "crates/agent_inmem/src/outbound/manager/test/summary.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test/code_tools.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/agent_inmem/src/testing.rs"
  - "rules/ast-grep-tests/rust-agent-session-funding-admits-test.yml"
  - "rules/ast-grep-tests/rust-agent-session-runtimes-hold-no-admission-test.yml"
  - "rules/ast-grep-tests/rust-session-funding-built-by-hosts-test.yml"
  - "rules/ast-grep/rust-agent-session-funding-admits.yml"
  - "rules/ast-grep/rust-agent-session-runtimes-hold-no-admission.yml"
  - "rules/ast-grep/rust-session-funding-built-by-hosts.yml"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(agent-sessions): decide agent-key funding in one gate

[#12478](https://github.com/macro-inc/macro/pull/12478), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

An agent that runs on its own API key couldn't start a session once its owner's included AI was used up, because the session-open check never asked about the key while the turn checks did; the key decision should live in one place so it can't drift again.

## Fix

`agent_api_keys::SessionFunding` is now the only admission for agent session work: the harness admits opens and turns through it, and the in-memory runtime funds each turn and its summaries through it, needing a `TurnFunding` only it can make. Two ast-grep rules refuse admitting session features, or holding a raw `AiAdmissionService`, anywhere else.

## How it was found

_not recorded_

## Prevention

- `agent_api_keys`: new `funding` tests (keyed work never asks the allowance; unkeyed work is admitted as its feature or refused; an unreadable key is a retryable failure and never charged; a keyed turn on another provider's model is refused).
- `agent_harness`: keyed in-memory agents open through the mention path and `open_managed_session` and take turns while billing denies; the same open without a key is refused; an unreadable key answers `Unavailable` without charging.
- `agent_inmem`: a keyed agent's summaries run on the key with the session's model and never ask the allowance.
- ast-grep rule tests for both new rules. `agent_api_keys` 19/19, `agent_harness` lib 605/605, `agent_inmem` 239/239, `just check` and clippy on the changed crates pass.

## Prior art

_not recorded_
