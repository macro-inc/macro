---
pr: 7888
title: "fix(github): treat a missing GitHub link as a status, not an error"
date: 2026-10-11
area: "github"
crates:
  - "authentication_service"
  - "github"
paths:
  - "crates/github/src/domain/models.rs"
  - "crates/github/src/domain/models/link.rs"
  - "crates/github/src/domain/ports/link.rs"
  - "crates/github/src/domain/service/link.rs"
  - "crates/github/src/domain/service/link_test.rs"
  - "crates/github/src/domain/service/link_test/lookup.rs"
  - "crates/github/src/outbound/pg_github_repo.rs"
  - "crates/github/src/outbound/pg_github_repo/test.rs"
  - "services/authentication_service/src/api/link/github.rs"
severity: user-facing
source: enriched
---

# fix(github): treat a missing GitHub link as a status, not an error

[#7888](https://github.com/macro-inc/macro/pull/7888), merged 2026-10-11.

## Symptom

Checking integration link status for an unlinked account returned the expected 404 but emitted three authentication service error logs.

## Root cause

The repository treated a missing link row as `RowNotFound`, and both the domain service and HTTP handler propagated it through error paths.

## Fix

`GithubLinkStatus` represents unlinked and expired credentials as domain results. `link.rs` and the repository return those statuses while the endpoint preserves its HTTP response contract.

## How it was found

APM showed frequent 404 responses and service logs showed matching `RowNotFound` errors.

## Prevention

`github/src/domain/service/link_test/lookup.rs` and `github/src/outbound/pg_github_repo/test.rs` update link-status coverage.

## Prior art

None found.
