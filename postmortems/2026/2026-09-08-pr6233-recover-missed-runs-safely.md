---
pr: 6233
title: "fix(cursor): recover missed runs safely"
date: 2026-09-08
area: "cursor"
crates:
  - "agent_fold"
  - "agent_harness"
  - "agent_runtime_protocol"
  - "agent_session"
  - "cursor_cloud_agents"
  - "fixtures"
  - "src"
  - "web"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-06d9cc84b26980c300da2331e8682b812404c632d70179d2d94780496e1318ea.json"
  - ".sqlx/query-0ebb2e76d326903270315dda9a1502008a38e942445fe8b18a4c94671029d56b.json"
  - ".sqlx/query-18fd730ea7a2734ac0d674edec980025a77971dac52498a2adb9470e6dc73787.json"
  - ".sqlx/query-1cde65d3dac81774186bec91e2b2f0144945e2536724a934a78479034274327b.json"
  - ".sqlx/query-221709e79628a00db4a4a982ee3a6c4d8138634bc34e4405308fb0e0249623ce.json"
  - ".sqlx/query-2eb18e3f867722e5a6e3e25c6952c642da1055b3de09e3dbc843b5102849f488.json"
  - ".sqlx/query-541351c610e04f6aea7c532c6b84aa117fd37024aca5a4c63afa1d05fc4eb6ce.json"
  - ".sqlx/query-5d22cc9a4e9c7757ab0243e90dd70688af88535341e392ca653c0f88e1a2df89.json"
  - ".sqlx/query-6052a544dcc99649a3df01c6027868ae55c4e32c85004811f3b038a2cacb0dfa.json"
  - ".sqlx/query-6e1b1c4306ffa8bc8cc78db45bfc4fad462085f93d231ab89abc5729f9431cd8.json"
  - ".sqlx/query-83d5eb3d426d02bbada68aecf26ea69520ad546a8e65d4a8365e35e4bf360af1.json"
  - ".sqlx/query-897ec3e8b1ad0f3315115d7a3bb4008e999a670f280eb3dbc5edd89039fbef2c.json"
  - ".sqlx/query-986cf6d4c512f565acc0f01fea9c5fc3271e7ef5a5dada1645f8b6994c3feda4.json"
  - ".sqlx/query-9e595b74206ab19e5d5fe85e7e730254799266365a092d62e246c0eddf6a63ab.json"
  - ".sqlx/query-c5342586b508b47ea90d6b891dd5303d319a4f659b0e5defbcb105bfc0968781.json"
  - ".sqlx/query-ca1e31a71912f75337f5351eb6656ec4b9b2eb2929959b66dbd2c0beb6cd2ed1.json"
  - "Cargo.lock"
  - "apps/web/scripts/agent-fold.test.ts"
  - "apps/web/src/features/block-agent/CHANNEL_BLOCK_NOTES.md"
  - "apps/web/src/features/block-agent/context/create-agent-session-feed.test.ts"
  - "apps/web/src/features/block-agent/context/create-agent-session-feed.ts"
  - "apps/web/src/features/block-agent/debug/replay/driver.ts"
  - "apps/web/src/features/block-agent/debug/replay/recording.test.ts"
  - "apps/web/src/features/block-agent/debug/replay/recording.ts"
  - "apps/web/src/lib/core/agent-fold/fold.worker.ts"
  - "apps/web/src/lib/core/agent-fold/wasm-module.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.ts"
  - "apps/web/src/lib/queries/agent-session/session-fold.test.ts"
  - "apps/web/src/lib/queries/agent-session/session-fold.ts"
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/agentSessionLogEntryDtoAllOf.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/agentSessionLogResponse.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_fold/Cargo.toml"
  - "crates/agent_fold/fixtures/load_replacement.jsonl"
  - "crates/agent_fold/src/domain/fold.rs"
  - "crates/agent_fold/src/domain/fold/content.rs"
  - "crates/agent_fold/src/domain/fold/replay.rs"
  - "crates/agent_fold/src/domain/fold/state.rs"
  - "crates/agent_fold/src/domain/fold/turn.rs"
  - "crates/agent_fold/src/domain/ingestion.rs"
  - "crates/agent_fold/src/domain/ingestion/test.rs"
  - "crates/agent_fold/src/domain/mod.rs"
  - "crates/agent_fold/src/domain/model/event.rs"
  - "crates/agent_fold/src/domain/ports.rs"
  - "crates/agent_fold/src/domain/test.rs"
  - "crates/agent_fold/src/domain/test/fold.rs"
  - "crates/agent_fold/src/domain/test/machine.rs"
  - "crates/agent_fold/src/domain/test/real_recordings.rs"
  - "crates/agent_fold/src/domain/test/replay.rs"
  - "crates/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@resumed_and_continued.jsonl.snap"
  - "crates/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@resumed_no_prompt.jsonl.snap"
  - "crates/agent_fold/src/inbound/wasm.rs"
  - "crates/agent_fold/src/inbound/wire.rs"
  - "crates/agent_fold/src/inbound/wire/test.rs"
  - "crates/agent_harness/src/domain/ports.rs"
  - "crates/agent_harness/src/domain/ports/test.rs"
  - "crates/agent_harness/src/domain/service.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/lifecycle.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/outbound/containers.rs"
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/agent_harness/src/outbound/cursor/pipe.rs"
  - "crates/agent_harness/src/outbound/daytona/manager.rs"
  - "crates/agent_harness/src/outbound/local/manager.rs"
  - "crates/agent_harness/src/outbound/namespace/manager.rs"
  - "crates/agent_harness/src/outbound/routing.rs"
  - "crates/agent_harness/src/outbound/routing/test.rs"
  - "crates/agent_harness/src/testing/helpers/containers.rs"
  - "crates/agent_runtime_protocol/src/domain/mod.rs"
  - "crates/agent_runtime_protocol/src/domain/schema/v0.rs"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/connection/test.rs"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/service/test/owner_binding.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
  - "crates/agent_session/src/domain/session/mod.rs"
  - "crates/agent_session/src/domain/session/session.rs"
  - "crates/agent_session/src/domain/session/tests.rs"
  - "crates/agent_session/src/domain/session/types.rs"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/agent_session/src/testing/test.rs"
  - "crates/cursor_cloud_agents/Cargo.toml"
  - "crates/cursor_cloud_agents/REPLAY.md"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/wire.rs"
  - "crates/cursor_cloud_agents/src/bin/cursor_cloud_agents.rs"
paths_total: 129
severity: user-facing
source: backfilled
---

# fix(cursor): recover missed runs safely

[#6233](https://github.com/macro-inc/macro/pull/6233), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Somehow we didn't know about `session/load`, which replays the ACP history. This is great that this exists. I've made it so that cursor *does not support resume* in its fake ACP init and we automatically fall back to session/load now. I changed it so that our query for log frames is now "find the most recent init followed by load" for the agent log repo.
- We have a table now where we store *all* raw cursor SSE frames etc. Then when we reconnect to cursor, we can "catch up," and also fold (different fold machine, the cursor ACP wrapper) the cursor stuff into the session/load result. Also I just want to have a corpus of raw cursor frames
- The frontend can now receive "snapshots" which means "replace literally all the fold stuff you've seen in the past with this new set" for the edge case of reconnecting to cursor in the browser and doing this catch-up thing live
- Also, we now do not reap cursor sessions that have not seen a acp frame for a long time (we prob want to change daytona too) if there is an open turn. Because some times it literally just thinks/etc takes a very long time

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/agent-fold.test.ts`
- `apps/web/src/features/block-agent/context/create-agent-session-feed.test.ts`
- `apps/web/src/features/block-agent/debug/replay/recording.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.test.ts`
- `apps/web/src/lib/queries/agent-session/session-fold.test.ts`
- `crates/agent_session/src/domain/session/tests.rs`

## Prior art

_not recorded_
