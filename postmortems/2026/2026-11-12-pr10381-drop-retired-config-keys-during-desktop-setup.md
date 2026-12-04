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
source: enriched
---

# fix(macrod): drop retired config keys during desktop setup

[#10381](https://github.com/macro-inc/macro/pull/10381), merged 2026-11-12.

## Symptom

Desktop agent setup could refuse to save a configuration written by an older release.

## Root cause

The in-place edit retained retired `identity`, `server`, and `credentials.scope` settings, which the current config parser rejected.

## Fix

Call `ConfigForm::drop_retired_settings` in the desktop setup path in `coding_agent_worker/src/service.rs`. Remove the retired settings before validation while preserving credential and workspace settings.

## How it was found

_not recorded_

## Prevention

`coding_agent_worker/src/service/test.rs` checks reconfiguration of an older file.

## Prior art

None found.
