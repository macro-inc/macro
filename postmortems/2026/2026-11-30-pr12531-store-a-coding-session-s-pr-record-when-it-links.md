---
pr: 12531
title: "fix(github): store a coding session's PR record when it links"
date: 2026-11-30
area: "github"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "agent_session"
  - "docs"
  - "github"
  - "github_pull_requests"
paths:
  - "Cargo.lock"
  - "apps/docs/integrations/github.mdx"
  - "crates/agent_harness/Cargo.toml"
  - "crates/agent_harness/src/outbound/session_tasks.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/session_task.rs"
  - "crates/agent_session/src/domain/session_task/test.rs"
  - "crates/github/AGENTS.md"
  - "crates/github/Cargo.toml"
  - "crates/github/src/domain/service/installation_tokens.rs"
  - "crates/github/src/domain/service/mod.rs"
  - "crates/github/src/domain/service/pull_request_records.rs"
  - "crates/github/src/domain/service/pull_request_tasks.rs"
  - "crates/github/src/domain/service/pull_request_tasks/test.rs"
  - "crates/github/src/domain/service/sync.rs"
  - "crates/github/src/domain/service/sync/notify_pr.rs"
  - "crates/github/src/domain/service/sync/notify_pr_activity.rs"
  - "crates/github/src/domain/service/sync/notify_pr_checks.rs"
  - "crates/github/src/domain/service/sync/realtime.rs"
  - "crates/github_pull_requests/src/domain/ports.rs"
  - "crates/github_pull_requests/src/domain/service.rs"
  - "crates/github_pull_requests/src/domain/service/changes/test.rs"
  - "docs/agent-guide/channels.md"
  - "services/agent_harness_service/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(github): store a coding session's PR record when it links

[#12531](https://github.com/macro-inc/macro/pull/12531), merged 2026-11-30.

## Symptom

A task linked by a coding session could lack the pull request record needed to open it in the app.

## Root cause

Only a GitHub webhook stored the record. The session's link operation associated the task without filling in a missing record.

## Fix

The task link succeeds independently and schedules a bounded delayed record fetch. The background service skips existing records and checks the session owner's installation access before writing an authorized record.

## How it was found

_not recorded_

## Prevention

`github/src/domain/service/pull_request_tasks/test.rs` and `agent_session/src/domain/session_task/test.rs` cover the link behavior and owner context.

## Prior art

None found.
