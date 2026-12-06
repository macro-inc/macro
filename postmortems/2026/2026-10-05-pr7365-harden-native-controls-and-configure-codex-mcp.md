---
pr: 7365
title: "fix(macrod): harden native controls and configure Codex MCP"
date: 2026-10-05
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/cli.rs"
  - "crates/coding_agent_worker/src/herdr/controls.rs"
  - "crates/coding_agent_worker/src/herdr/controls/test.rs"
  - "crates/coding_agent_worker/src/herdr/mcp.rs"
  - "crates/coding_agent_worker/src/herdr/mcp/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): harden native controls and configure Codex MCP

[#7365](https://github.com/macro-inc/macro/pull/7365), merged 2026-10-05.

## Symptom

Native session controls could send duplicate keys or act on stale permission prompts. A remote model change could appear to succeed without confirmation.

## Root cause

The worker retried unconfirmed submissions and did not consistently validate the visible native dialog and state generation before acting.

## Fix

Reject unconfirmed submission and model changes to running sessions. Recheck recognized approval dialogs in the Herdr controls, bound calls with timeouts, and use native MCP configuration with private credential storage.

## How it was found

_not recorded_

## Prevention

Cover native input, stale prompts, and MCP settings in `crates/coding_agent_worker/src/herdr/acp_agent/test.rs`, `controls/test.rs`, and `mcp/test.rs`.

## Prior art

None found.
