---
pr: 6037
title: "fix(channel_bots): restore a teammate in-channel replies; agent sessions move to a teammate"
date: 2026-08-30
area: "channel_bots"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "bot_id"
  - "document_storage_service"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/macroAi.ts"
  - "apps/web/src/lib/core/component/UserIcon.tsx"
  - "apps/web/src/lib/core/constant/macroNew.ts"
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/bot_id/src/lib.rs"
  - "crates/bot_id/src/test.rs"
  - "services/agent_harness_service/justfile"
  - "services/agent_harness_service/src/containers/test.rs"
  - "services/agent_harness_service/src/main.rs"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(channel_bots): restore a teammate in-channel replies; agent sessions move to a teammate

[#6037](https://github.com/macro-inc/macro/pull/6037), merged 2026-08-30.

## Symptom

Mentions of the classic in-channel assistant stopped getting replies.

## Root cause

The classic mention had been routed to the in-memory harness, which was unarmed in production.

## Fix

The channel bot path handles the classic mentions again. `bot_id/src/lib.rs` and `macroNew.ts` define a distinct identity for agent sessions, and `ChannelInput.tsx` offers it behind `ENABLE_CHAT_V3_AGENTS`.

## How it was found

_not recorded_

## Prevention

`macro_new_id_is_stable_and_distinct_from_macro` in `bot_id/src/test.rs` checks the new identity.

## Prior art

- [#5834](https://github.com/macro-inc/macro/pull/5834): Removed the classic channel reply pipeline that this fix restores.
