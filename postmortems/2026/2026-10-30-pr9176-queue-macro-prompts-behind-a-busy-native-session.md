---
pr: 9176
title: "fix(macrod): queue Macro prompts behind a busy native session"
date: 2026-10-30
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/controls.rs"
  - "crates/coding_agent_worker/src/herdr/controls/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): queue Macro prompts behind a busy native session

[#9176](https://github.com/macro-inc/macro/pull/9176), merged 2026-10-30.

## Symptom

A prompt sent to a busy native session could be rejected instead of waiting behind the active turn.

## Root cause

The native prompt bridge treated a running turn, outstanding transcript activity, or a blocked exit confirmation as a reason to refuse input.

## Fix

Have `acp_agent.rs` follow the active turn, relay its output and permission dialogs, and submit the queued prompt once the turn ends. Dismiss the native exit confirmation before submitting.

## How it was found

_not recorded_

## Prevention

`herdr/acp_agent/test.rs` covers waiting behind the busy native turn, and the native controls tests cover dialog handling.

## Prior art

None found.
