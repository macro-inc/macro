---
pr: 12825
title: "fix(agents): stop telling coding agents to put Macro links in pull requests"
date: 2026-12-01
area: "agents"
crates:
  - "agent_harness"
  - "agent_session"
  - "prompt"
paths:
  - ".agents/skills/git/SKILL.md"
  - "crates/agent_harness/src/domain/model/coding_preferences/open_pull_requests.md"
  - "crates/agent_harness/src/domain/model/coding_preferences/test.rs"
  - "crates/agent_session/src/inbound/toolset/set_pull_request.rs"
  - "crates/prompt/src/pull_requests.rs"
severity: user-facing
source: backfilled
---

# fix(agents): stop telling coding agents to put Macro links in pull requests

[#12825](https://github.com/macro-inc/macro/pull/12825), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Coding agents keep putting Macro task and session links in GitHub PR text, which leaks internal content.

## Fix

The internal MCP instructions, the open-pull-requests coding preference, the `set_pull_request` tool description and the git skill now say never to put a Macro URL in a PR or commit, and to name a task by its reference (MACRO-7029) instead. Registering the PR with `set_pull_request` still links it to the session in Macro.

## How it was found

_not recorded_

## Prevention

- `cargo test -p prompt --lib pull_requests` (the instructions carry the new rule and no longer ask for the link).
- `cargo test -p agent_harness --lib coding_preferences`, 17 passing, with a new test that the pull-request workflow carries no Macro links.
- `cargo check -p agent_harness -p agent_session`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
