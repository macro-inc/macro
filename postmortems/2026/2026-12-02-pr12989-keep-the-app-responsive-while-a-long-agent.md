---
pr: 12989
title: "fix(agent-sessions): keep the app responsive while a long agent session streams"
date: 2026-12-02
area: "agent-sessions"
crates:
  - "agent_fold"
  - "agent_session"
  - "agent_session_realtime"
  - "folds"
  - "web"
paths:
  - "apps/web/scripts/agent-fold.test.ts"
  - "apps/web/src/features/block-agent/component/parts/TextPart.tsx"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/markdown-sections.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/markdown-sections.ts"
  - "apps/web/src/lib/queries/agent-session/log.test.ts"
  - "apps/web/src/lib/queries/agent-session/log.ts"
  - "apps/web/src/lib/queries/agent-session/realtime-protocol.ts"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/agent_session/src/domain/service/test/turn_projection.rs"
  - "crates/agent_session/src/domain/work_registration.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime.rs"
  - "crates/agent_session/src/outbound/connection_gateway_realtime/test.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/agent_session_realtime/src/outbound/redis_stream/publisher.rs"
  - "crates/folds/agent_fold/src/domain/model.rs"
  - "crates/folds/agent_fold/src/domain/model/event.rs"
  - "crates/folds/agent_fold/src/domain/model/event/test.rs"
  - "crates/folds/agent_fold/src/inbound/wasm.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agent-sessions): keep the app responsive while a long agent session streams

[#12989](https://github.com/macro-inc/macro/pull/12989), merged 2026-12-02.

## Symptom

Typing could lag while a long agent session streamed in another split.

## Root cause

Streaming repeatedly rewrote or refetched large cached logs, reported fold changes more often than needed, and reparsed the entire growing Markdown reply.

## Fix

The agent session log caches after streaming pauses, and `AgentSession.ts` skips full refetch for turn updates marked `logLive`. The fold coalesces changed messages and `StaticMarkdown.tsx` renders stable Markdown sections separately from the growing tail.

## How it was found

Chromium profiling reproduced the lag with long transcripts and attributed main-thread time to cache work, folding, and rendering.

## Prevention

`apps/web/src/lib/core/agent-session/AgentSession.test.ts`, `src/lib/queries/agent-session/log.test.ts`, and the Markdown section tests cover the optimized paths.

## Prior art

None found.
