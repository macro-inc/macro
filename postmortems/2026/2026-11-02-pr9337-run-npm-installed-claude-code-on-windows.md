---
pr: 9337
title: "fix(macrod): run npm-installed Claude Code on Windows"
date: 2026-11-02
area: "macrod"
crates:
  - "coding_agent_worker"
  - "docs"
paths:
  - ".github/workflows/test_macrod_update.yml"
  - "apps/docs/AI/bring-your-own.mdx"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/e2e/windows_claude_code_test.ps1"
  - "crates/coding_agent_worker/src/executable.rs"
  - "crates/coding_agent_worker/src/executable/test.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/claude_code.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/codex.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/test_macrod_update.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/test_macrod_update/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): run npm-installed Claude Code on Windows

[#9337](https://github.com/macro-inc/macro/pull/9337), merged 2026-11-02.

## Symptom

On Windows, the macrod Claude Code preset could fail to install its adapter or start the
CLI from an npm installation.

## Root cause

Path lookup preferred extensionless shell scripts over Windows shims, and the Node SDK
could not spawn a `.cmd` shim directly.

## Fix

`crates/coding_agent_worker/src/executable.rs` looks for Windows executable extensions
and resolves the npm shim to its target when needed. `npm_adapter.rs` requests the
unwrapped target for the Node-spawned CLI.

## How it was found

_not recorded_

## Prevention

`crates/coding_agent_worker/src/executable/test.rs` covers executable and shim
selection. `crates/coding_agent_worker/e2e/windows_claude_code_test.ps1` runs npm
installation and preset startup in the macrod update workflow.

## Prior art

- [#6882](https://github.com/macro-inc/macro/pull/6882): Also resolves the installed CLI used by an npm ACP adapter.
