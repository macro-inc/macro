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
source: enriched
---

# fix(agents): stop telling coding agents to put Macro links in pull requests

[#12825](https://github.com/macro-inc/macro/pull/12825), merged 2026-12-01.

## Symptom

Coding agent pull requests could expose internal task or session links in their descriptions.

## Root cause

`SESSION_BACKLINK` and the open-pull-requests preference explicitly directed agents to include the session URL.

## Fix

`pull_requests.rs`, the coding preference, the `set_pull_request` description, and the git skill tell agents to use task references and omit internal URLs from pull requests and commits. Tool-based session registration still records the link internally.

## How it was found

Existing agent pull requests contained task and session URLs, which were traced to the prompt instructions.

## Prevention

`crates/agent_harness/src/domain/model/coding_preferences/test.rs` checks that pull-request guidance forbids internal links.

## Prior art

None found.
