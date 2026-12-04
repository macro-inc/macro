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
source: backfilled
---

# fix(agent): say a model is unavailable when its provider account is down

[#12490](https://github.com/macro-inc/macro/pull/12490), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a22d5f-c491-7350-9c38-6a108ee88659 (MACRO-6780)

Macro agent session: https://macro.com/app/agent/dbcbf40a-3c9c-59de-96bf-1ebd7201db9e

## Fix

A turn on Macro's key that the provider refuses because Macro's account there is suspended or out of credit (`genai_telemetry::provider_account::account_unavailable` on the rig completion error's status and body) now ends with a new `model_unavailable` failure notice: "<Model> is unavailable right now. Choose another model to continue." Turns on an agent's own key keep the old generic failure.

## How it was found

_not recorded_

## Prevention

- New tests in `agent_inmem`: a turn whose provider answers with Fireworks' 412 suspended body returns a `model_unavailable` notice (with no provider text in the error), and the same failure on an agent's own key gets no notice.
- `cargo test -p agent_inmem --lib` (240 pass), `-p agent_runtime_protocol -p agent_fold` pass; `just check` passes; the fold TS types were regenerated with `just gen-agent-fold-types` and match.
- No screenshots: the notice renders through the existing `FailureNoticeCard`, which shows any kind's title and body the same way.

## Prior art

_not recorded_
