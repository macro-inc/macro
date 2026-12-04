---
pr: 13413
title: "fix(github): allow reading pull request diffs"
date: 2026-12-03
area: "github"
crates:
  - "github"
paths:
  - "crates/github/AGENTS.md"
  - "crates/github/src/outbound/github_sync_client.rs"
  - "crates/github/src/outbound/pull_request_diff.rs"
  - "crates/github/src/outbound/pull_request_diff/test.rs"
severity: user-facing
source: enriched
---

# fix(github): allow reading pull request diffs

[#13413](https://github.com/macro-inc/macro/pull/13413), merged 2026-12-03.

## Symptom

A pull request's metadata loaded but fetching its diff returned HTTP 403.

## Root cause

`pull_request_diff.rs` requested only pull-request read permission for its installation credential. The diff representation also required contents read permission.

## Fix

The diff loader requests both read permissions. The credential remains scoped to the requested repository and the existing installation ownership check applies.

## How it was found

_not recorded_

## Prevention

`crates/github/src/outbound/pull_request_diff/test.rs` covers the scoped credential request and metadata and diff responses.

## Prior art

None found.
