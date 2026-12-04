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
source: enriched
---

# fix(cursor): show a failed Cursor run as a notice and trace why it failed

[#8867](https://github.com/macro-inc/macro/pull/8867), merged 2026-10-28.

## Symptom

A failed Cursor run could expose a raw internal report in the transcript while giving operators little detail about the underlying failure.

## Root cause

Stream errors in `cursor_cloud_agents/src/domain/service.rs` were discarded, and ingestion traces did not record the outcome of a failed run.

## Fix

The adapter maps a failed run to `RunFailed` with a `ProviderRunFailed` notice and a link to the provider's run page. It also logs stream failures and records the ingest outcome.

## How it was found

A production run ended in `ERROR`, and logs showed discarded stream errors without run-level reasons.

## Prevention

`crates/cursor_cloud_agents/src/domain/service/test.rs` checks failed-run handling and notice output.

## Prior art

None found.
