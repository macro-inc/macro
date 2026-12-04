---
pr: 8359
title: "fix(github): recover stale grants while preserving existing links"
date: 2026-10-20
area: "github"
crates:
  - "authentication_service"
  - "fusionauth"
  - "github"
  - "web"
paths:
  - ".sqlx/query-74001908e096c8a385879654ad39d78ab16d62661412e0023d2f50cd7025a222.json"
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-auth/client.test.ts"
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "crates/fusionauth/AGENTS.md"
  - "crates/fusionauth/Cargo.toml"
  - "crates/fusionauth/src/identity_provider.rs"
  - "crates/fusionauth/src/identity_provider/link.rs"
  - "crates/fusionauth/src/identity_provider/test.rs"
  - "crates/fusionauth/src/identity_provider/unlink.rs"
  - "crates/github/AGENTS.md"
  - "crates/github/Cargo.toml"
  - "crates/github/src/domain/models.rs"
  - "crates/github/src/domain/models/link.rs"
  - "crates/github/src/domain/ports/link.rs"
  - "crates/github/src/domain/service/link.rs"
  - "crates/github/src/domain/service/link_test.rs"
  - "crates/github/src/domain/service/link_test/recovery.rs"
  - "crates/github/src/inbound.rs"
  - "crates/github/src/outbound/github_auth_client.rs"
  - "crates/github/src/outbound/github_auth_client/test.rs"
  - "crates/github/src/outbound/pg_github_repo.rs"
  - "crates/github/src/outbound/pg_github_repo/test.rs"
  - "docs/agent-guide/settings.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/oauth2/github.rs"
severity: user-facing
source: backfilled
---

# fix(github): recover stale grants while preserving existing links

[#8359](https://github.com/macro-inc/macro/pull/8359), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Deleting a Macro account can leave other accounts sharing its GitHub grant
pointing to a missing FusionAuth identity. Status checks then fail instead
of asking for reauthentication. Reconnect also deleted the Macro link
before OAuth completed, and an existing-link callback could return without
refreshing the grant.

This is independent of the frontend scrolling fix in #8329.

## Fix

OAuth first verifies the GitHub account. The service then refreshes its
grant, or stores it under the current identity if the former owner is
gone, before updating the surviving shared links. User and GitHub-account
locks coordinate reconnects and disconnects.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-auth/client.test.ts`
- `crates/github/src/domain/service/link_test.rs`

## Prior art

_not recorded_
