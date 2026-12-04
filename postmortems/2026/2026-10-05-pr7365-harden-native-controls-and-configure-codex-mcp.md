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
source: backfilled
---

# fix(macrod): harden native controls and configure Codex MCP

[#7365](https://github.com/macro-inc/macro/pull/7365), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Native sessions now reject unconfirmed submissions, avoid duplicate Enter/control-C input, and forward only recognized permission dialogs after rechecking their state. Model changes after launch direct users to the native session instead of pretending to change it remotely.

Codex receives Macro HTTP and stdio MCP servers through native configuration with private credential files; credentials are kept out of command arguments. Claude uses the same private storage. Herdr commands have bounded timeouts.

Validation: all 131 coding_agent_worker tests passed, including stale permission guards, MCP configuration and secret handling, and idle submission timeout. Scoped `just check` passed. Installed Codex accepted the generated HTTP MCP configuration.

Stack: follows #7364 (session recovery), above #7363, #7362, #7361 and Wolf's #7075. Review this diff against its base branch. Native Herdr input remains best-effort because its API has no atomic conditional send.

Next layer: #7366. Complete stack and validation notes: #7366.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
