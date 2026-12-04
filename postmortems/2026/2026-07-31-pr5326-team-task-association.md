---
pr: 5326
title: "fix(github): team task association"
date: 2026-07-31
area: "github"
crates:
  - "github"
  - "macro_db_client"
paths:
  - ".sqlx/query-2d689689caf98fbfbb437fe34129b37a1ece02e7c4189d0619ea741f74f05bdf.json"
  - ".sqlx/query-2d860324def387468b6b089c4be85a965281da729a7cba15f0f0c9d97f296e94.json"
  - ".sqlx/query-76f6793eaead8c4f3a2aa4b02ad573beda79b93bfd874acc1b2059cbe041d8a3.json"
  - ".sqlx/query-f8d5930bc985a02933afc33e8a908915e3a70baebc90ba622768f69cf87f68cf.json"
  - "crates/github/src/domain/models/mod.rs"
  - "crates/github/src/domain/models/sync.rs"
  - "crates/github/src/domain/ports/sync.rs"
  - "crates/github/src/domain/service/sync/mod.rs"
  - "crates/github/src/domain/service/sync/test.rs"
  - "crates/github/src/outbound/pg_github_sync_repo.rs"
  - "crates/github/src/outbound/pg_github_sync_repo/test.rs"
  - "crates/macro_db_client/migrations/20260731123644_add_team_id_to_github_pr_tasks.sql"
severity: user-facing
source: backfilled
---

# fix(github): team task association

[#5326](https://github.com/macro-inc/macro/pull/5326), merged 2026-07-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes how fanout for task-slug -> teams is handled. We now only associate 1 team with a given github pr to prevent a user with multiple github links from accidentally linking things across teams.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
