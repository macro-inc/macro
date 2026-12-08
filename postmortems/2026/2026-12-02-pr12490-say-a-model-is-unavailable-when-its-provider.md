---
pr: 12490
title: "fix(agent): say a model is unavailable when its provider account is down"
date: 2026-12-02
area: "agent"
crates:
  - "agent_inmem"
  - "agent_runtime_protocol"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "docs/runbooks/ai-providers.md"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: enriched
---

# fix(agent): say a model is unavailable when its provider account is down

[#12490](https://github.com/macro-inc/macro/pull/12490), merged 2026-12-02.

## Symptom

A turn using an app-managed provider account returned a generic internal error when the provider suspended that account.

## Root cause

The agent turned the classified provider-account failure into the generic prompt refusal shown to the user.

## Fix

`agent_inmem/src/domain/agent.rs` maps unavailable managed accounts to a model-unavailable notice, and `agent_runtime_protocol/src/domain/turn.rs` carries the new failure kind. The notice identifies the affected model and invites the user to choose another.

## How it was found

A user report and production spans showed provider account suspension and a generic failure in the affected turns.

## Prevention

`crates/agent_inmem/src/domain/agent/test.rs` adds failure-notice coverage.

## Prior art

None found.
