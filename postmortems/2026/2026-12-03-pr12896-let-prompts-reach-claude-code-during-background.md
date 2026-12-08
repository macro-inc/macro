---
pr: 12896
title: "fix(macrod): let prompts reach Claude Code during background shells"
date: 2026-12-03
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): let prompts reach Claude Code during background shells

[#12896](https://github.com/macro-inc/macro/pull/12896), merged 2026-12-03.

## Symptom

Prompts to a native Claude Code session could wait for a background shell to finish. Stop could also send Escape at an idle prompt and open the rewind menu.

## Root cause

The Herdr adapter treated the runtime's working status as an open turn even after the native transcript recorded its end.

## Fix

Track transcript turn state in `herdr/acp_agent.rs` and catch up before deciding whether a prompt must wait. Stop sending interrupts once the transcript shows the turn ended.

## How it was found

_not recorded_

## Prevention

Add background-shell prompt and Stop coverage in `crates/coding_agent_worker/src/herdr/acp_agent/test.rs`.

## Prior art

- [#9176](https://github.com/macro-inc/macro/pull/9176): Added queuing of prompts behind a busy native session.
- [#9188](https://github.com/macro-inc/macro/pull/9188): Earlier native Herdr interrupt handling.
