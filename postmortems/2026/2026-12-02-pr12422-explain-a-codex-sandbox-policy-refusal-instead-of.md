---
pr: 12422
title: "fix(macrod): explain a Codex sandbox policy refusal instead of \"Internal error\""
date: 2026-12-02
area: "macrod"
crates:
  - "agent_fold"
  - "agent_runtime_protocol"
  - "coding_agent_worker"
  - "folds"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/codex_policy.rs"
  - "crates/coding_agent_worker/src/codex_policy/test.rs"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/harness/test.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: enriched
---

# fix(macrod): explain a Codex sandbox policy refusal instead of "Internal error"

[#12422](https://github.com/macro-inc/macro/pull/12422), merged 2026-12-02.

## Symptom

An operator-hosted agent could show only “Internal error” when its sandbox mode was refused by machine policy.

## Root cause

The ACP adapter returned a generic JSON-RPC error while the actionable reason and local policy path lived in its details.

## Fix

Recognize the documented policy refusal in `coding_agent_worker/src/codex_policy.rs`. Have the bridge emit a typed, user-facing `SandboxModeNotAllowed` notice without exposing the operator's local file path.

## How it was found

_not recorded_

## Prevention

Add classifier and bridge tests in `coding_agent_worker/src/codex_policy/test.rs` and `harness/test.rs`, and fold coverage in `agent_fold/src/domain/test/fold.rs`.

## Prior art

None found.
