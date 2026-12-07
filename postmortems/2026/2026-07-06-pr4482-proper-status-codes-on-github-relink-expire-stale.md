---
pr: 4482
title: "fix(auth): proper status codes on GitHub relink, expire stale link caps"
date: 2026-07-06
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-d05f5cfa9fc6c226d8b63517805851fddb3cf3a5129edc7e2caa141878b33a28.json"
  - "rust/cloud-storage/authentication_service/src/api/oauth2/github.rs"
  - "rust/cloud-storage/macro_db_client/src/in_progress_user_link.rs"
  - "rust/cloud-storage/macro_db_client/src/in_progress_user_link/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): proper status codes on GitHub relink, expire stale link caps

[#4482](https://github.com/macro-inc/macro/pull/4482), merged 2026-07-06.

## Symptom

Relinking an already-linked identity could fail while the client saw HTTP 200. Stale attempts could also keep a user at the pending-link limit.

## Root cause

`GithubLinkError::into_response` returned only the JSON error body with a success code. The pending-link count included expired rows until the cleanup job deleted them.

## Fix

`api/oauth2/github.rs` maps link errors to explicit failure statuses, including 409 for an existing link. `in_progress_user_link.rs` applies a shared 24-hour age to the count cutoff and cleanup.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/macro_db_client/src/in_progress_user_link/test.rs` adds `count_excludes_expired_links` to check that only recent attempts count.

## Prior art

None found.
