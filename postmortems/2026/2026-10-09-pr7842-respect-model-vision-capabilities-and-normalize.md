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
source: enriched
---

# fix(ai): respect model vision capabilities and normalize image uploads

[#7842](https://github.com/macro-inc/macro/pull/7842), merged 2026-10-09.

## Symptom

Users could upload images to text-only models. Image-capable providers could also reject image URLs without usable bytes or MIME information.

## Root cause

Model discovery did not expose vision capability to all composer paths, and static-file image references were not consistently normalized for providers.

## Fix

Pass per-model image support from model discovery to the composers and block incompatible uploads or sends. Warn when existing history contains images. Normalize static-file image references through the attachment service with MIME information.

## How it was found

_not recorded_

## Prevention

The diff adds model discovery coverage in the `model_load` tests.

## Prior art

None found.
