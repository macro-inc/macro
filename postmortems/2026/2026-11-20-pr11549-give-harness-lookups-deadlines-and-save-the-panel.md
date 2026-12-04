---
pr: 11549
title: "fix(macrod): give harness lookups deadlines and save the panel's logs"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
  - "docs"
paths:
  - ".gitignore"
  - "apps/docs/AI/bring-your-own.mdx"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/log_file.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session/test.rs"
  - "crates/coding_agent_worker/src/outbound/stream.rs"
  - "crates/coding_agent_worker/src/outbound/stream/test.rs"
  - "crates/coding_agent_worker/src/tui/logging.rs"
  - "crates/coding_agent_worker/src/tui/logging/test.rs"
  - "crates/coding_agent_worker/src/tui/runner.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/logs.rs"
  - "crates/coding_agent_worker/src/update/install.rs"
  - "crates/coding_agent_worker/src/update/log.rs"
  - "crates/coding_agent_worker/src/update/log/test.rs"
severity: user-facing
source: backfilled
---

# fix(macrod): give harness lookups deadlines and save the panel's logs

[#11549](https://github.com/macro-inc/macro/pull/11549), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The macrod control panel kept its logs only in a 500-line in-memory buffer, so after an exit, a kill or an OOM nothing said what macrod was doing or why it stopped.

Separately, the trigger-stream client's owner lookup (`GET /harnesses/me`) and bound-agent lookup (`GET /harnesses/me/agents`), and the harness calls a trigger awaits inline (session create, control, prompt), had no deadline. A service that accepted a request and never answered held the serve loop forever: no triggers were processed until macrod restarted. A bound-agent refresh that failed also dropped a healthy stream.

Task: https://macro.com/app/task/01a1c0f2-58fb-793f-9bb7-0bd278c8c629. Builds on the closed #10147.

## Fix

- `src/outbound/stream.rs`: `ANSWER_TIMEOUT` (10 s) per request on every lookup and on the event stream's response head only (`tokio::time::timeout` around `send()`), so the long-lived body keeps streaming. It replaces the presence-only timeout.
- `src/outbound/agent_session.rs`: `CALL_TIMEOUT` (60 s) on session create and control calls; generous because a control call can wait on the session's runtime handshake.
- `src/daemon.rs`: a bound-agent refresh that fails warns and keeps the open stream, and the next 10 s refresh tries again; one the service answers with 401/403 (`CredentialsRefused`, typed in `stream.rs`) ends the stream instead, saying the harness was likely removed and to pair again.
- `src/tui/logging.rs`, `src/log_file.rs`: every Logs-tab line is also appended to `logs/<config name>.log` beside the config (`~/.macrod/logs/macrod.log` by default, `~/.macrod/profiles/logs/<profile>.log` for a profile), 0600 in a 0700 directory, rotated at 10 MB to one `.1`. Saving starts once the config lock is held, so each file has one writer; lines logged before then are written first. The update log shares the rotating append.
- `src/main.rs`, `src/tui/runner.rs`, `src/update/install.rs`: a start line (version, pid, config, handoff) and the exit reason: quit, terminal input closed, update restart, error, panic (hook), SIGHUP/SIGTERM (logged, then exit 128 + signal). A start line with no exit line before the next marks a killed process.
- The Logs tab shows the saved path; `AGENTS.md`, the bring-your-own-agent troubleshooting entry and `.gitignore` (repo-root `just run` log) are updated.

The last commit (the 401/403 handling) was compiled and tested by CI only: local builds were being killed by memory pressure on the build host.

Known unrelated failure: `update::install::test::stages_the_verified_binary_next_to_the_executable` fails locally only under a 077 umask (expects mode 0755); it is untouched here.


Macro: MACRO-5055

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
