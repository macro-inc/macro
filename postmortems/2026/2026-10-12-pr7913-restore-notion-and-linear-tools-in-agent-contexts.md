---
pr: 7913
title: "fix(import): restore Notion and Linear tools in agent contexts"
date: 2026-10-12
area: "import"
crates:
  - "ai_tools"
  - "import"
  - "mcp_select"
  - "mcp_service"
  - "pipedream_mcp"
  - "src"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/import/src/domain/service/prompts.rs"
  - "crates/import/src/domain/service/test.rs"
  - "crates/mcp_select/src/lib.rs"
  - "crates/mcp_select/src/test.rs"
  - "crates/pipedream_mcp/src/domain/ports.rs"
  - "crates/pipedream_mcp/src/outbound/api.rs"
  - "deny.toml"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "services/mcp_service/Cargo.toml"
  - "services/mcp_service/src/config.rs"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: backfilled
---

# fix(import): restore Notion and Linear tools in agent contexts

[#7913](https://github.com/macro-inc/macro/pull/7913), merged 2026-10-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The in-app agent and MCP server exposed `ImportNotionPage` and the import ledger tools with an unwired import context, so Notion imports and Linear tracking failed with "Import tracking is not available in this context."

Wire the existing import service into both hosts, using their existing entity creators, connector stores, usage admission/recording, and import-update notifications. Hosts without the shared connector key retain their existing behavior. The Notion fallback can now read page blocks through connectors such as Pipedream instead of skipping every page when `notion-fetch` is unavailable. The selector ignores stored Pipedream accounts on hosts without Pipedream configuration, so native Notion, Linear, and Slack connections remain available.

This is a small restoration of the existing pipeline, separate from #7819: no migrations, direct provider API implementation, or import UI changes. Hexagonal boundaries checked: this is composition wiring and an existing domain prompt; authorization, deduplication, and import policy remain in their owning services.

Validation:
- `cargo test -p import`: 123 passed, including the updated fallback prompt regression and existing deduplication/normalization coverage.
- `cargo test -p mcp_service`: 31 passed.
- `cargo test -p ai_tools`: 63 passed.
- `just check` and `cargo x deps --check` pass.
- Live connector imports were not run; CI Chromium smoke tests pass.
- All 26 CI checks pass on `1e6cfa584cc04ae49e454918e5a826c95f2aebaa`.
- `cargo test -p mcp_select`: 7 passed; the new native-fallback regression failed before the fix.
- `cargo test -p pipedream_mcp`: 23 passed.
- `cargo deny --all-features check`: passed. The policy now allows the existing credential-redaction test subscriber and records a scoped exception for the unmaintained `unsafe-libyaml` dependency used by local/CI tooling; there is no patched release. Security advisory checks remain enabled.

Configuration: the in-app agent harness already has the shared connector key and Pipedream credentials in dev/prod. The public MCP server already has the key but still needs `PIPEDREAM_CLIENT_ID`, `PIPEDREAM_CLIENT_SECRET`, and `PIPEDREAM_PROJECT_ID` references to its environment's existing document-cognition settings. Native connections work without those settings. No Doppler configuration was changed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
