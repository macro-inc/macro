---
pr: 7632
title: "fix(macrod): wait for a herdr tab's shell before starting its agent"
date: 2026-10-06
area: "macrod"
crates:
  - "channels"
  - "coding_agent_worker"
paths:
  - "crates/channels/src/domain/reference_sharing.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/coding_agent_worker/src/herdr/cli.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/herdr_tui.rs"
  - "crates/coding_agent_worker/src/tui/config_form.rs"
  - "crates/coding_agent_worker/src/tui/quickstart/test.rs"
  - "crates/coding_agent_worker/src/tui/ui/modals.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/config.rs"
  - "crates/coding_agent_worker/src/tui/ui/quickstart.rs"
  - "crates/coding_agent_worker/src/tui/ui/theme.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): wait for a herdr tab's shell before starting its agent

[#7632](https://github.com/macro-inc/macro/pull/7632), merged 2026-10-06.

## Symptom

Session `80f75a6c…` failed with `herdr agent start failed: agent_pane_busy … is not an available shell`. macrod opened a herdr tab in the session's new worktree, slept a fixed 800ms, then ran `herdr agent start`. The worktree's `.envrc` kept direnv evaluating `use flake` for about 9s, so the shell wasn't at its prompt yet and herdr refused. `--timeout` only covers agent readiness, not the shell prompt.

## Root cause

_not recorded_

## Fix

- Drop the sleep. Retry `agent start` every 250ms while herdr returns `agent_pane_busy`, for up to 10s. Any other error, or a pane still busy at 10s, fails as before.
- `HerdrError::pane_busy()`, sharing the error-code check with `missing_agent()`.

## How it was found

_not recorded_

## Prevention

- `an_agent_waits_for_a_shell_still_loading_its_environment`: a fake herdr reports the pane busy twice, then starts; launch succeeds on the third try.
- `quickstart_groups_herdr_agents_apart_from_headless_ones`: render test for the grouping.
- `cargo test -p coding_agent_worker` (165 pass), clippy clean for the crate, `just check` OK. Tests compiled with `SQLX_OFFLINE=true` because the local DB is behind main's migrations; this crate's tests don't use a database.

## Prior art

_not recorded_
