---
pr: 12122
title: "fix(macrod): send Herdr launches as plain shell input"
date: 2026-12-01
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/cli.rs"
  - "crates/coding_agent_worker/src/herdr/cli/hc.rs"
  - "crates/coding_agent_worker/src/herdr/cli/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): send Herdr launches as plain shell input

[#12122](https://github.com/macro-inc/macro/pull/12122), merged 2026-12-01.

## Symptom

A native agent launch could fail with a shell parse error before the agent started.

## Root cause

Herdr Core could decorate the launch line with a sender tag when both terminals had reported agent status. The line was intended as shell input.

## Fix

In the Herdr CLI send path, omit sender identity for launch commands so the shell receives plain input. Keep sender metadata for agent prompts.

## How it was found

The PR body records a tagged launch and syntax error on an isolated Herdr Core instance.

## Prevention

`crates/coding_agent_worker/src/herdr/cli/test.rs` adds `only_the_launch_send_omits_hc_sender_identity`.

## Prior art

- [#9237](https://github.com/macro-inc/macro/pull/9237): introduced the launch send affected by sender tagging.
