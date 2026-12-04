---
pr: 7842
title: "fix(ai): respect model vision capabilities and normalize image uploads"
date: 2026-10-09
area: "ai"
crates:
  - "agent"
  - "agent_fold"
  - "agent_harness"
  - "agent_harness_service"
  - "agent_inmem"
  - "agent_runtime_protocol"
  - "cursor_cloud_agents"
  - "folds"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ChatComposer.test.tsx"
  - "apps/web/src/features/agents-view/components/ChatComposer.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/block-agent/component/AgentComposer.tsx"
  - "apps/web/src/features/block-agent/component/prompt-action.ts"
  - "apps/web/src/features/block-agent/state/image-input.ts"
  - "apps/web/src/features/block-agent/ui/AgentInput.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/lib/core/constant/servers.test.ts"
  - "apps/web/src/lib/core/constant/servers.ts"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/agentModelDto.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/agentModelDtoSupportsImages.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent/src/test/test_convert.rs"
  - "crates/agent_harness/src/inbound/model_load.rs"
  - "crates/agent_harness/src/inbound/model_load/test.rs"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/agent_inmem/src/domain/model_options.rs"
  - "crates/agent_inmem/src/domain/model_options/test.rs"
  - "crates/agent_inmem/src/domain/models.rs"
  - "crates/agent_inmem/src/domain/models/test.rs"
  - "crates/agent_inmem/src/domain/session.rs"
  - "crates/agent_inmem/src/outbound/local_attachments.rs"
  - "crates/agent_inmem/src/outbound/local_attachments/test.rs"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/cursor_cloud_agents/src/domain/error.rs"
  - "crates/folds/agent_fold/src/domain/model/metadata.rs"
  - "crates/folds/agent_fold/src/domain/model_selection.rs"
  - "crates/folds/agent_fold/src/domain/model_selection/test.rs"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@command_invocation.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@elicitation_claude_single_select.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@long_multi_resume.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@plan_todo.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@real_multi_turn.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@real_single_turn.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@resumed_and_continued.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@resumed_no_prompt.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@subagent_claude_code.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@subagent_cursor.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_derive_their_pinned_metadata@subagent_opencode.jsonl.snap"
  - "docs/AGENT_GUIDE/ai-chat.md"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(ai): respect model vision capabilities and normalize image uploads

[#7842](https://github.com/macro-inc/macro/pull/7842), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Image uploads currently reach models that cannot accept them, and some providers reject uploaded image URLs because the image data or MIME type is unavailable.

Expose researched per-model vision capabilities through model discovery, block image uploads and sends for text-only models, and show an actionable warning when existing conversation history contains images. Normalize Macro static-file images through the existing attachment service in all environments, including the MIME information Gemini requires, and use canonical image references from the development frontend.

Validation:
- 98 targeted frontend tests, full TypeScript checking, and `just check` pass.
- Rust tests pass for agent, agent_inmem, agent_fold, and agent_harness; affected suites and agent_runtime_protocol were rerun after the final warning change.
- Local browser verified blocked text-only uploads, Gemini image upload and follow-up, Kimi continuation, and the warning when switching image history to a text-only model.
- Live provider probes confirmed supported and unsupported image input. DeepSeek and Muse were unavailable with configured access; Cerebras returned 403.

Merge validation: resolved conflicts with current main while preserving model-speed controls. The agent_inmem suite passes (124 tests, one ignored), Cursor agent suite passes (234 tests), targeted Cursor Clippy passes, and regenerated SDK types pass SDK checking.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/ChatComposer.test.tsx`
- `apps/web/src/features/block-agent/ui/AgentInput.test.tsx`
- `apps/web/src/lib/core/constant/servers.test.ts`
- `crates/agent/src/test/test_convert.rs`

## Prior art

_not recorded_
