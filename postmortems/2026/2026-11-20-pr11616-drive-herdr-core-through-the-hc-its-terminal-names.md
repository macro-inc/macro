---
pr: 11616
title: "fix(macrod): drive herdr-core through the hc its terminal names"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/herdr.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/cli.rs"
  - "crates/coding_agent_worker/src/herdr/test.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/herdr_tui.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "crates/coding_agent_worker/src/tui/herdr_pane.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(macrod): drive herdr-core through the hc its terminal names

[#11616](https://github.com/macro-inc/macro/pull/11616), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

macrod ran herdr-core by the bare name `hc`, leaving the lookup to `PATH`. A process `hc run` starts inherits the herdr-core server's `PATH`, not the shell's, so an `hc` in a login-only directory was not found: viewer tabs and `macrod herdr-acp` failed with "could not run herdr". The agent catalog also looked `hc` up in a `PATH` scan that never included it, so the herdr agents always read unavailable under herdr-core.

Task: https://macro.com/app/task/01a1c1df-4568-7878-aaa5-b2ede43b2c16

## Fix

- `src/herdr.rs`: in a herdr-core terminal (`HC_TERMINAL_ID`), the session carries the absolute `hc` path from `HC_BIN` and every `hc` call runs it. `detect()` reads the environment into a pure `from_environment()`, which returns `HcBinMissing` when `HC_BIN` is unset or empty, even with an inherited `HERDR_ENV=1`; there is no `PATH` fallback. The error says to update herdr-core and restart the terminal.
- `src/daemon.rs`, `src/acp_agent.rs`: without `HC_BIN` the daemon still runs sessions in the folder macrod was started from but opens no herdr tabs, and logs the error once; `macrod herdr-acp` exits with it.
- `src/tui/herdr_pane.rs`: a session pane still treats a terminal without `HC_BIN` as herdr-core (only herdr-core sets `HC_TERMINAL_ID`), so it leaves status reporting to the window.
- `src/tui/agent_catalog/herdr_tui.rs`: the herdr agents need no `PATH` command under herdr-core; without `HC_BIN` they are not offered (the daemon log and `macrod herdr-acp` name `HC_BIN`).
- `src/herdr/cli.rs`: a herdr command that will not start names its binary, so a dangling `HC_BIN` after an upgrade explains itself.
- herdr 0.9 (`HERDR_ENV=1`) is unchanged: it still runs `herdr` from `PATH`.
- `README.md`, `AGENTS.md` and the agent guide's ai-chat page describe the rule.

Tested locally: `cargo test -p coding_agent_worker --bins` passes except `update::install::test::stages_the_verified_binary_next_to_the_executable`, which fails only under a 077 umask and is untouched here.


Macro: MACRO-5078

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
