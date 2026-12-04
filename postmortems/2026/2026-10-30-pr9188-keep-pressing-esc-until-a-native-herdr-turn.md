---
pr: 9188
title: "fix(macrod): keep pressing Esc until a native Herdr turn actually stops"
date: 2026-10-30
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

# fix(macrod): keep pressing Esc until a native Herdr turn actually stops

[#9188](https://github.com/macro-inc/macro/pull/9188), merged 2026-10-30.

## Symptom

Stopping a native Herdr agent turn could report it canceled while the agent was still working.

## Root cause

In `herdr/acp_agent.rs`, cancel pressed Escape once and reported cancellation after a fixed wait. In terminal Vim mode the first press could just leave insert mode.

## Fix

Poll Herdr after each Escape and retry at most three times while the agent stays busy. Report cancellation once it stops, or continue following the turn if it stays busy.

## How it was found

A live ACP test showed Herdr still reporting working after the cancellation response, and a second Escape stopped the turn.

## Prevention

Add the multiple-Escape cancellation regression in `crates/coding_agent_worker/src/herdr/acp_agent/test.rs`.

## Prior art

None found.
