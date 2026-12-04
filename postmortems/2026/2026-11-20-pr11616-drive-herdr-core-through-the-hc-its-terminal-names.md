---
pr: 11616
title: "fix(macrod): drive herdr-core through the hc its terminal names"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/herdr.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/cli.rs"
  - "crates/coding_agent_worker/src/herdr/test.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/herdr_tui.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "crates/coding_agent_worker/src/tui/herdr_pane.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(macrod): drive herdr-core through the hc its terminal names

[#11616](https://github.com/macro-inc/macro/pull/11616), merged 2026-11-20.

## Symptom

Viewer tabs and native agent commands could fail under Herdr core, and the agent catalog could report them unavailable.

## Root cause

The worker looked up `hc` on PATH, but a process launched by the terminal server inherited a different PATH from the interactive shell.

## Fix

Read the absolute binary path from `HC_BIN` in `coding_agent_worker/src/herdr.rs` and use it for commands and catalog checks. Report missing configuration and allow the daemon to keep running without opening Herdr tabs.

## How it was found

_not recorded_

## Prevention

Add environment and availability cases in `crates/coding_agent_worker/src/herdr/test.rs` and `tui/agent_catalog/test.rs`.

## Prior art

None found.
