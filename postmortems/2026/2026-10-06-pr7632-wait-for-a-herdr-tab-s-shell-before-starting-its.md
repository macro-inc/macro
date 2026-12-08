---
pr: 7632
title: "fix(macrod): wait for a herdr tab's shell before starting its agent"
date: 2026-10-06
area: "macrod"
crates:
  - "channels"
  - "coding_agent_worker"
paths:
  - "crates/channels/src/domain/reference_sharing.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/cli.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/herdr_tui.rs"
  - "crates/coding_agent_worker/src/tui/config_form.rs"
  - "crates/coding_agent_worker/src/tui/quickstart/test.rs"
  - "crates/coding_agent_worker/src/tui/ui/modals.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/config.rs"
  - "crates/coding_agent_worker/src/tui/ui/quickstart.rs"
  - "crates/coding_agent_worker/src/tui/ui/theme.rs"
severity: user-facing
source: enriched
---

# fix(macrod): wait for a herdr tab's shell before starting its agent

[#7632](https://github.com/macro-inc/macro/pull/7632), merged 2026-10-06.

## Symptom

Launching an agent in a new Herdr tab could fail with `agent_pane_busy` while the shell was still initializing.

## Root cause

The Herdr adapter slept a fixed 800 ms before starting the agent, even when worktree environment initialization took longer.

## Fix

In `coding_agent_worker/src/herdr/acp_agent.rs`, retry the busy-pane error every 250 ms for up to ten seconds. Add the classifier in `herdr/cli.rs` and group the agent types separately in the TUI.

## How it was found

A failed launch returned `agent_pane_busy` while the new worktree was loading its environment.

## Prevention

Add a busy-then-ready launch case in `herdr/acp_agent/test.rs` and a grouping regression in `tui/quickstart/test.rs`.

## Prior art

None found.
