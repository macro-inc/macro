---
pr: 6882
title: "fix(macrod): run the installed CLI behind the npm ACP adapters, and own the child spawn"
date: 2026-09-23
area: "macrod"
crates:
  - "channels"
  - "coding_agent_worker"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/channels/src/domain/dm.rs"
  - "crates/coding_agent_worker/Cargo.toml"
  - "crates/coding_agent_worker/config.example.toml"
  - "crates/coding_agent_worker/src/config.rs"
  - "crates/coding_agent_worker/src/config/test.rs"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/harness.rs"
  - "crates/coding_agent_worker/src/harness/test.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/outbound/acp_probe.rs"
  - "crates/coding_agent_worker/src/outbound/acp_probe/test.rs"
  - "crates/coding_agent_worker/src/outbound/acp_process.rs"
  - "crates/coding_agent_worker/src/outbound/acp_process/test.rs"
  - "crates/coding_agent_worker/src/outbound/mod.rs"
  - "crates/coding_agent_worker/src/runtime/test.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/claude_code.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/codex.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "crates/coding_agent_worker/src/tui/app.rs"
  - "crates/coding_agent_worker/src/tui/config_form.rs"
  - "crates/coding_agent_worker/src/tui/config_form/test.rs"
  - "crates/coding_agent_worker/src/tui/quickstart.rs"
  - "crates/coding_agent_worker/src/tui/quickstart/test.rs"
  - "crates/coding_agent_worker/src/tui/runner.rs"
  - "crates/coding_agent_worker/src/tui/ui.rs"
severity: user-facing
source: enriched
---

# fix(macrod): run the installed CLI behind the npm ACP adapters, and own the child spawn

[#6882](https://github.com/macro-inc/macro/pull/6882), merged 2026-09-23.

## Symptom

Codex adapter sessions could reject every prompt with HTTP 400 when the configured model required a newer CLI.

## Root cause

The npm ACP adapter selected its bundled older CLI from `PATH`. The worker also used process-wide or shell-based working directory workarounds for spawning adapters.

## Fix

`coding_agent_worker` passes the absolute installed executable through the adapter environment and keeps adapter installations for direct invocation. `AcpProcess` sets the child working directory itself and owns supervision through the SDK transport.

## How it was found

The adapter listed the configured model as a synthetic entry and returned an upgrade-required error for prompts. The model appeared as a real catalog entry when the installed CLI was selected explicitly.

## Prevention

`crates/coding_agent_worker/src/outbound/acp_process/test.rs` exercises inherited and configured environment, working directory, exit handling, stderr, and process cleanup.

## Prior art

- [#6859](https://github.com/macro-inc/macro/pull/6859): Earlier change to select the installed CLI through the adapter environment.
- [#6877](https://github.com/macro-inc/macro/pull/6877): Earlier ACP process spawn rewrite combined with the CLI selection fix.
