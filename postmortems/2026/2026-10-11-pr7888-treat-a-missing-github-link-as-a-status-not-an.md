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
source: backfilled
---

# fix(github): treat a missing GitHub link as a status, not an error

[#7888](https://github.com/macro-inc/macro/pull/7888), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

- `PgGithubRepo::get_github_link_by_user_id` turned a missing row into `Err(sqlx::Error::RowNotFound)`.
- The service string-matched `"no rows returned"` to turn that into `GithubError::NoLinkFound`.
- The handler mapped `NoLinkFound` to 404.

All three layers are `#[instrument(err)]`, so a normal "not linked" answer was logged at ERROR three times.

The web client (`apps/web/src/lib/queries/auth/github-link.ts`) expects:

| Response | Client state |
| --- | --- |
| 200 | linked |
| 428 | `reauthentication_required` |
| any other error | `unlinked` |

So the response codes are correct; only the logging is wrong.

## Fix

`GET /auth/link/github/status` already answers "not linked" with a 404 that the web client treats as `unlinked`. But it reaches that answer through the error path, so every status check from a user without GitHub logs **three ERROR lines** in authentication-service. This PR makes "not linked" (and "token expired") a normal domain result. The HTTP contract is unchanged.

## How it was found

_not recorded_

## Prevention

Run after merging `main` (`b720f9c562`):

- `cargo test -p github` against a freshly migrated local Postgres with `SQLX_OFFLINE` unset: **309 passed, 0 failed**. This includes `main`'s new draft and mergeability tests. New unit tests cover not linked (no token check), linked with a valid token, expired token → `ReauthenticationRequired`, and a FusionAuth failure → `Err(Internal)`. The repository tests now assert `Ok(None)` for missing rows.
- `SQLX_OFFLINE=true cargo check -p authentication_service --tests` passes.
- `just check` passes: cargo fmt and the ast-grep code rules.


<div><a href="https://cursor.com/agents/bc-d40a6b74-7340-5285-9779-109b8ab21d87?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-d40a6b74-7340-5285-9779-109b8ab21d87&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
