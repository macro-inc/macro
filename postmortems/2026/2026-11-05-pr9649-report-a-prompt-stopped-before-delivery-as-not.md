---
pr: 9649
title: "fix(macrod): report a prompt stopped before delivery as not delivered"
date: 2026-11-05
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
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: enriched
---

# fix(macrod): report a prompt stopped before delivery as not delivered

[#9649](https://github.com/macro-inc/macro/pull/9649), merged 2026-11-05.

## Symptom

Stopping a queued prompt to a native agent could show it as sent even though the agent never received it.

## Root cause

The Herdr adapter dropped the waiting prompt and returned a canceled outcome that represented a delivered turn.

## Fix

`acp_agent.rs` returns a JSON-RPC error with `FailureNoticeKind::PromptNotDelivered` when Stop prevents delivery. The fold records the notice and the existing message failure card can show it.

## How it was found

_not recorded_

## Prevention

`herdr/acp_agent/test.rs` covers stopping a waiting prompt and `agent_fold/src/domain/test/fold.rs` covers its notice.

## Prior art

None found.
