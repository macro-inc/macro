---
pr: 6656
title: "fix(agents): keep waiting on live Cursor runs and announce under the right parent"
date: 2026-09-19
area: "agents"
crates:
  - "cursor_cloud_agents"
  - "lexical-service"
  - "web"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "services/lexical-service/src/endpoints/agent-announcement.test.ts"
  - "services/lexical-service/src/endpoints/agent-announcement.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
severity: user-facing
source: enriched
---

# fix(agents): keep waiting on live Cursor runs and announce under the right parent

[#6656](https://github.com/macro-inc/macro/pull/6656), merged 2026-09-19.

## Symptom

Agent announcements displayed an unknown reply target. A quiet but still-running Cursor
turn could also time out before it finished.

## Root cause

The lexical endpoint still supplied `channelId` after the reply node switched to
`parent`. The Cursor run loop reconnected on brief silence and exhausted a fixed polling
budget while the run was still active.

## Fix

`services/lexical-service/src/endpoints/agent-announcement.ts` supplies the parent
object. `crates/cursor_cloud_agents/src/domain/service.rs` keeps a quiet stream while
the run is active and backs off polling with a longer time budget. The agent transcript
gives a recovery action when a turn fails.

## How it was found

The lexical service reported TS2353 for the stale argument, and run traces showed
polling stop while the remote run was still running.

## Prevention

`services/lexical-service/src/endpoints/agent-announcement.test.ts` parses the
serialized reply target, and `.github/workflows/web-app-check-main.yml` checks
lexical-service types. `crates/cursor_cloud_agents/src/domain/service/test.rs` covers
quiet streams, reconnect behavior, and terminal failure wording.

## Prior art

- [#6443](https://github.com/macro-inc/macro/pull/6443): Changes the reply-target node from a channel ID to a parent object.
- [#6459](https://github.com/macro-inc/macro/pull/6459): Adds dropped-stream resume before polling.
