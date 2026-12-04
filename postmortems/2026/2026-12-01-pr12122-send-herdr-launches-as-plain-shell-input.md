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
source: backfilled
---

# fix(macrod): send Herdr launches as plain shell input

[#12122](https://github.com/macro-inc/macro/pull/12122), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

When both terminals have reported agent status, Herdr Core can add a sender tag to a launch command. A login shell can reject the resulting line as a parse error before the coding agent starts.

Herdr Core 0.1.14 and 0.1.18 use the same local sender-tag rule. The launch send first shipped in macrod v2026.10.31.0 (#9237). Setting `notes = false` in `~/.config/herdr-core/config.toml` disables tagging globally as a workaround.

## Fix

- Drop the sender ID from the child process that sends the launch command. Preserve routing, prompt attribution, and the retry for terminals that are still starting.
- Record a debug field for successful plain launch sends and cover launch and prompt child environments in a regression test.

On an isolated hc 0.1.14 core, the baseline produced a tagged command and a zsh parse error. The patch started a stand-in agent in the login shell and preserved the sender tag on the subsequent prompt. [Terminal recording](https://github.com/macro-inc/macro/blob/pr-assets/12122/herdr-launch-proof.mp4?raw=true)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
