---
pr: 10381
title: "fix(macrod): drop retired config keys during desktop setup"
date: 2026-11-12
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/service.rs"
  - "crates/coding_agent_worker/src/service/test.rs"
  - "crates/coding_agent_worker/src/tui/config_form.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): drop retired config keys during desktop setup

[#10381](https://github.com/macro-inc/macro/pull/10381), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Desktop setup ("Run agents on this computer") edits an existing `~/.macrod/macrod.toml` in place. A file written by an older macrod can still contain `[identity]`, `scope` in `[credentials]`, or `[server]`, which the config no longer accepts. Every save then failed at "Connect this computer" with *the edited config would not load; the value was rejected before writing*, and nothing in the desktop app could fix it.

## Fix

- `ConfigForm::drop_retired_settings` removes those keys; `macrod service` setup calls it before saving, keeping the credential and the rest of the file.
- Regression test for reconfiguring an old config.
- Crate `AGENTS.md` updated.

MACRO-01a1cd21-1de0-7be6-942a-11719ccf4452

Macro agent session: https://macro.com/app/agent/b470cdfa-1c09-5fed-aaf1-74dc5c194c43

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
