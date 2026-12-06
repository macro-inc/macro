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
source: enriched
---

# fix(agent-sessions): decide agent-key funding in one gate

[#12478](https://github.com/macro-inc/macro/pull/12478), merged 2026-12-01.

## Symptom

An agent configured with its own API key could fail to open a session after its owner's included AI allowance ran out.

## Root cause

The harness's open path applied allowance unconditionally while turn admission already considered the agent key. Summary funding took another path.

## Fix

Use `agent_api_keys::SessionFunding` for session opens, turns, and summary funding. Require a `TurnFunding` from that gate in the in-memory runtime.

## How it was found

A production trace showed session initialization returning `AllowanceExhausted` without a key lookup.

## Prevention

Add tests in `agent_api_keys/src/domain/funding/test.rs` and `agent_harness/src/domain/service/test/quota.rs`. Add ast-grep rules for centralized session admission, runtime dependencies, and funding construction.

## Prior art

None found.
