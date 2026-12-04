---
pr: 7903
title: "fix(agent-harness): report a missing Cursor key as not connected instead of 502"
date: 2026-10-11
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_harness/src/domain/capability_discovery.rs"
  - "crates/agent_harness/src/domain/model_load.rs"
  - "crates/agent_harness/src/inbound/capability_discovery.rs"
  - "crates/agent_harness/src/inbound/model_load.rs"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/src/model_providers/cursor.rs"
  - "services/agent_harness_service/src/model_providers/cursor/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): report a missing Cursor key as not connected instead of 502

[#7903](https://github.com/macro-inc/macro/pull/7903), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

- When the caller has no stored Cursor API key, `PgCursorApiKeys::resolve` returns `HarnessError::CursorNotConnected`.
- Both Cursor probes, `CapabilityProbe` and `CursorModelProbe`, turned every key-resolution error into `Failed(...)`. The inbound handlers map `Failed` to 502 Bad Gateway and log it at error. A user who simply hasn't connected Cursor therefore produced an immediate 502 on every discovery.
- The traffic comes from the new-chat composer. `NewChatPage`'s `selected()` keeps an explicitly chosen agent even when it is unavailable, and otherwise falls back to `options()[0]`. `capabilityTarget()` then still targets `cursor` for the built-in Cursor agent while the roster marks it "Connect Cursor to start it". That fires a discovery request for a user without a Cursor key.

## Fix

- Both probes now map `CursorNotConnected` to `Disconnected`, which the handlers already return as 409 Conflict and don't log as an error. Other key-resolution errors still map to `Failed`, so they stay 502.
- The `Disconnected` docs and the 409 OpenAPI description now read "Macrod runtime or Cursor account is not connected". The agent-harness `openapi.json`, SDK spec and `types.gen.ts` are regenerated; their diff is only that description.

Possible follow-up, not in this PR: skip capability discovery in the composer when the selected agent has an `unavailableReason`.

## How it was found

_not recorded_

## Prevention

- New test `a_caller_without_a_cursor_key_is_not_connected_rather_than_a_provider_failure`. It gives `CursorModels` a key source that returns `CursorNotConnected` and asserts both probes return `Disconnected`. With the old `Failed` mapping restored, the test fails.
- `cargo test -p agent_harness_service --bin agent_harness_service model_providers`: 8 passed, against a local Redis for the `macrod` tests.
- `bun run gen-api agent-harness --check`: generated types are up to date.
- `bun run sync-specs && bun run generate` in `packages/sdk` leaves only the description change.
- `just check`: OK.


<div><a href="https://cursor.com/agents/bc-ef68644a-b987-5851-a08c-841d4bec97da?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ef68644a-b987-5851-a08c-841d4bec97da&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
