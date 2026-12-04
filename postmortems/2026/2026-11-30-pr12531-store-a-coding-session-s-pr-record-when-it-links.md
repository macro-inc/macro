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
source: backfilled
---

# fix(github): store a coding session's PR record when it links

[#12531](https://github.com/macro-inc/macro/pull/12531), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

A task opens its linked pull request in Macro only when Macro has stored that pull request's record. Today only a GitHub webhook event stores it. A coding session that records its pull request (`set_pull_request`, or `link_task` on a session that has one) links it to the task directly. When GitHub sends no event for that pull request, the task's header chip and its side panel can only link to GitHub, even though the repository has an App installation Macro knows.

## Fix

When a session links its pull request to a task, `PullRequestTaskLinkService::link` writes the link as before, and that write alone decides the call's result. It then schedules a background record write, which runs 60 seconds later in the link's trace:

1. If the session owner, or one of their teams, already has a record of the pull request, it stops (new `GithubPullRequestService::stored_sources`). When webhooks arrive, the webhook has written by then and this path costs two reads.
2. Otherwise it signs as the App and asks GitHub for the installation on the pull request's repository.
3. It reads that installation's Macro sources and checks that the session owner has a claim to it. This is the rule `InstallationTokenService` applies before it mints a token for a user: a user source equal to the owner, or a team source the owner belongs to.
4. It mints the same installation token the webhook mints and fetches the pull request with the same `get_pull_request_details`. The token never leaves the call.
5. It builds the record with the existing `EnrichedGithubPullRequest::from_details`, then stores it for each of the installation's sources that has no record yet. It uses the same per-source upsert, realtime push and Kafka pull-request-updated event as the webhook. Records that already exist are left alone: moving one's status ahead of the webhook would make the webhook skip the notification for that change.

A repository the App isn't installed on, or an installation the owner has no claim to, stores nothing. Any other failure is a warning carrying the error's kind, the installation id and the pull number. It never carries the error's text, whose request URL names the repository's owner. The write is one `github.pull_request.store_linked` span with `installation_id`, `repository_id` and `outcome` (`stored`, `already_stored`, `not_installed`, `no_claim`, `failed`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
