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
source: enriched
---

# fix(github): recover stale grants while preserving existing links

[#8359](https://github.com/macro-inc/macro/pull/8359), merged 2026-10-20.

## Symptom

GitHub link status could fail after deletion of the owner of a shared grant.
Reconnecting could remove the existing link before consent succeeded or return without
refreshing it.

## Root cause

Surviving links still referenced the removed identity. The client deleted its current
link before OAuth, and the service had no reliable recovery path for an existing stale
link.

## Fix

`apps/web/src/lib/service-clients/service-auth/client.ts` starts reconnect while
retaining the link. `crates/github/src/domain/service/` verifies the account, stores the
refreshed grant under a surviving identity when needed, and coordinates link updates
with locks. `crates/fusionauth/src/identity_provider/` classifies missing users and
bounds grant requests.

## How it was found

_not recorded_

## Prevention

`crates/github/src/domain/service/link_test/recovery.rs` covers grant and link recovery.
`crates/fusionauth/src/identity_provider/test.rs`, the GitHub repository and client
tests, and `apps/web/src/lib/service-clients/service-auth/client.test.ts` cover related
request and reconnect behavior.

## Prior art

- [#7888](https://github.com/macro-inc/macro/pull/7888): Also maps missing GitHub link state to a recoverable status.
