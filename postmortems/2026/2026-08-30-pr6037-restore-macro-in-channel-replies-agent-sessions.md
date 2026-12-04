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
source: backfilled
---

# fix(channel_bots): restore a teammate in-channel replies; agent sessions move to a teammate

[#6037](https://github.com/macro-inc/macro/pull/6037), merged 2026-08-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restores the classic a teammate in-channel reply pipeline that #5834 removed (prod has been silently dropping every a teammate mention since, because the in-memory harness is unarmed there), and moves agent sessions to a new first-party "macro(new)" bot (a teammate) offered in the mention typeahead behind the existing ENABLE_CHAT_V3_AGENTS flag — two bots, two paths, no rollout env var.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
