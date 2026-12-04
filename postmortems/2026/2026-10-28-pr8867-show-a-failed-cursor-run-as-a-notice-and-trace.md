---
pr: 8867
title: "fix(cursor): show a failed Cursor run as a notice and trace why it failed"
date: 2026-10-28
area: "cursor"
crates:
  - "agent_runtime_protocol"
  - "cursor_cloud_agents"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-fold/generated/types.ts"
  - "crates/agent_runtime_protocol/src/domain/turn.rs"
  - "crates/cursor_cloud_agents/src/domain/error.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "packages/sdk/generated/agent-fold/index.ts"
severity: user-facing
source: backfilled
---

# fix(cursor): show a failed Cursor run as a notice and trace why it failed

[#8867](https://github.com/macro-inc/macro/pull/8867), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Prod session `01a17920-0bbb-773b-bbb3-67559f69d9e2` (a @cursor mention in #bug-reports) failed after two minutes of normal work. Cursor reported the run as `status: ERROR` right after the agent read a screenshot. The person saw the raw report as the turn's error:

```
 ● cursor run run-982e1723-… ended in Error
 ├ crates/cursor_cloud_agents/src/domain/service.rs:2114
 ╰ Tracing spans: …
```

Nothing recorded why it failed:

- Cursor's API carries no reason for a failed run. The run record, the `result` event (`{runId, status, durationMs, git}`) and the docs have no error field, and there's no events endpoint. The run's cursor.com page is the only place that says why.
- The stream's `error` events were dropped without a log (`CursorEvent::Error { .. } => break None`). Prod journals hold 393 in the last 30 days: `stream_unavailable` (238) and `stream_error` (155).
- `cursor.run.ingest` had no outcome field, and the harness logged nothing for the run. All 7 ERROR runs in the last 30 days look the same.

## Fix

- `RunFailed` (`domain/error.rs`) is the refusal a run gets when it ends in neither `FINISHED` nor `CANCELLED`. It carries a new `FailureNoticeKind::ProviderRunFailed` notice: "Cursor run failed", plus an **Open in Cursor** link to `cursor.com/agents/<bcId>`. The web app already renders notices generically through `FailureNoticeCard`, so no frontend change is needed beyond the regenerated types.
- `run_failure` (`domain/service.rs`) builds it for both terminal paths: the live stream or poll, and a terminal status recovered after a restart. It reads the last journaled `error` event for the run and records `cursor.run.status`, `cursor.run.error.code` and `cursor.run.error.message` on the `cursor.run.ingest` span. It also emits a structured warning with those fields.
- Every stream `error` event is now logged with its code and message before the loop gives up on the connection.
- Cursor's stream error message is not put in the person's notice. Every one seen in prod describes the stream, not the run, so it would misstate why the run failed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
