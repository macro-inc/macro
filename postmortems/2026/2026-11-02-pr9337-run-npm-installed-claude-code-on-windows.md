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
source: backfilled
---

# fix(macrod): run npm-installed Claude Code on Windows

[#9337](https://github.com/macro-inc/macro/pull/9337), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

macrod has shipped Windows builds and installers, but nothing exercised Claude Code on Windows, and the Claude Code preset could not run there from an npm install:

- PATH lookup tried the bare command name first. Node's Windows installer and every global npm package put an extensionless shell script (`npm`, `claude`) beside the `.cmd` shim, so macrod resolved `npm` to a script Windows cannot launch, and the ACP adapter install failed.
- The adapter passes `CLAUDE_CODE_EXECUTABLE` to the Claude Agent SDK, which starts it with Node's `child_process.spawn` without a shell. Node refuses `.cmd` files there, so an npm-installed `claude.cmd` could never start.

## Fix

- **`executable.rs`:** on Windows, look up only `.exe`, `.cmd`, `.bat` and `.com` names, or the name as given when it already has an extension. `npm_shim_target_or_self` reads npm's `cmd-shim` script and returns the program it runs (`…\claude-code\bin\claude.exe`, or a Node script's `.js`, which the SDK runs with Node).
- **`npm_adapter.rs`:** `cli_spawned_by_node` marks adapters that start their CLI through Node. Claude Code sets it. Codex does not: `codex-acp` is a native program that launches `.cmd` files itself, so it keeps the shim.
- **Windows CI e2e** (`e2e/windows_claude_code_test.ps1`, run by `test_macrod_update`): installs Claude Code from npm, checks `detect-agents`, runs `macrod service --agent claude-code` so it installs and configures the adapter (pairing goes to a closed local port, so CI never reaches a real deployment), then opens an ACP `session/new` through the configured adapter. That starts Claude Code itself and needs no sign-in.
- **Docs:** `bring-your-own.mdx` no longer lists `npx` as a requirement and says both Claude Code install methods work on Windows. Updated the crate `AGENTS.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `.github/workflows/test_macrod_update.yml`
- `tooling/xtask/crates/xtask_workflows/src/workflows/test_macrod_update.rs`

## Prior art

_not recorded_
