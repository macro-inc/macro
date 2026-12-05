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
source: enriched
---

# fix(github): stop a comment on an issue linking a task as a pull request

[#12573](https://github.com/macro-inc/macro/pull/12573), merged 2026-12-01.

## Symptom

A task mentioned in a comment on a plain GitHub issue could gain a nonexistent pull request link and move to In Review.

## Root cause

`handle_comment.rs` processed `issue_comment` events as pull request comments without checking the associated item type.

## Fix

Require `is_associated_with_pull_request()` before linking tasks from a comment. Keep the existing pull request comment path.

## How it was found

_not recorded_

## Prevention

`crates/github/src/domain/service/sync/test.rs` covers both plain issues and pull requests.

## Prior art

None found.
