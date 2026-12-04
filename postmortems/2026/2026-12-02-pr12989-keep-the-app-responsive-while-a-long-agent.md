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
source: backfilled
---

# fix(agent-sessions): keep the app responsive while a long agent session streams

[#12989](https://github.com/macro-inc/macro/pull/12989), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Typing anywhere in the app lagged badly while a long agent session streamed in a split beside it.

## Fix

Four main-thread costs that grew with the session or the reply are removed: the log cache is written once the stream pauses, a turn starting or ending no longer refetches the whole log (the turn event now carries `logLive`), the fold reports each changed message once per run instead of once per frame, and a streamed reply re-renders only its last markdown section.

## How it was found

_not recorded_

## Prevention

Same machine and setup, typing in the channel for 60 s from the start of a turn in the long session (14–16 MB log):

| | main | this branch |
| --- | --- | --- |
| key to next frame, p99 / max | 363 / 556 ms | 18 / 21 ms |
| keys delayed over 100 ms | 44 of 749 | 0 of 749 |
| long frames (max) | 21 (614 ms) | 1 (79 ms) |
| renderer CPU | 132% of a core | 32% |
| whole-log refetches | 2 × 1.9 MB | 0 |

Typing for 30 s about two minutes into a long reply (70–78 KB of text), before and after the last two commits:

| | without coalescing and sections | this branch |
| --- | --- | --- |
| key to next frame, p99 / max | 276 / 337 ms | 19 / 40 ms |
| keys delayed over 100 ms | 45 | 0 |
| long frames (max) | 21 (363 ms) | 2 (66 ms) |
| fold payload per run | 1.3–1.8 MB | 66–78 KB |

Tests added: the appender waits for a pause (`log.test.ts`); a `logLive` update does not refetch while one without it still does (`AgentSession.test.ts`); turn changes publish through `publish_turn_updated` and the gateway payload keeps the old shape without `logLive` (Rust); `coalesce` keeps one event per message, a new message's kind and place, and never merges across a replacement (Rust), and the wasm batch test reads the same state as frame-by-frame pushes; the markdown section splitter, which cuts only where Lexical's importer starts a new top-level block (never inside its code fences, `<details>`, HTML `<blockquote>`, `<system_notification>`, `$$` math or raw HTML, and never leaving a blank-only section), and sectioned rendering giving the same DOM as a whole render for samples of each of those while keeping finished sections' nodes (`StaticMarkdown.test.tsx`).

Not covered: the cache write still runs at any 5 s pause in a turn (a long tool call), so a large log can still cost one 150–250 ms task per such pause; a reply with no headings or code fences stays one section.

## Prior art

_not recorded_
