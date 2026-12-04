---
pr: 12573
title: "fix(github): stop a comment on an issue linking a task as a pull request"
date: 2026-12-01
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/domain/models/sync.rs"
  - "crates/github/src/domain/service/sync/handle_comment.rs"
  - "crates/github/src/domain/service/sync/test.rs"
severity: user-facing
source: backfilled
---

# fix(github): stop a comment on an issue linking a task as a pull request

[#12573](https://github.com/macro-inc/macro/pull/12573), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

GitHub sends `issue_comment` for comments on issues and on pull requests alike, and the comment handler linked any task a comment mentioned under the item's pull request key. A comment on a plain issue therefore gave the task a pull request pill for a PR that does not exist, moved the task to In Review, and had the app reply on the issue with the task link. The handler now ignores comments on items that are not pull requests, following the webhook's existing rule for these events: it stores PR records and sends comment notifications only when `is_associated_with_pull_request()` holds, and `check_run` events without a PR are skipped the same way. Links that earlier issue comments created are left in place.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
