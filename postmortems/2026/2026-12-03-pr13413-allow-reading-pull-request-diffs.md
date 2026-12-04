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
source: backfilled
---

# fix(github): allow reading pull request diffs

[#13413](https://github.com/macro-inc/macro/pull/13413), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Pull request metadata loads with a `pull_requests:read` installation token, but GitHub rejects the diff representation with HTTP 403 unless the token also has `contents:read`.

## Fix

- Request both read permissions when loading a pull request diff, preserving the installation ownership check and single-repository scope.
- Cover the scoped token request, metadata response, and diff response with an HTTP adapter regression test.
- Document the diff-specific permission requirement in the GitHub crate guide.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
