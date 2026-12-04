---
pr: 11453
title: "fix(auth): release the Google identity a refused Gmail connect linked"
date: 2026-11-19
area: "auth"
crates:
  - "authentication_service"
  - "email_service"
  - "macro_db_client"
  - "user_link_cleanup_handler"
paths:
  - ".sqlx/query-09c4ed2d01f4927c9acccfa3a9440c4e9ad01a639af9bb7f0d04b10d4af726a1.json"
  - ".sqlx/query-2c64392652498b5d105bc4e33aa7e9aa0743d151d908ac0dee0a714f6ec62f43.json"
  - ".sqlx/query-3d3ef801ec84913f876f93c0a514d7359f1c30588b553447fe1c6942ef7a9aa4.json"
  - ".sqlx/query-55e48af0ad851f509e8941e8cd4a1e1e7dd641a781342dbe9a1036b71f10dd72.json"
  - ".sqlx/query-a8a1181a9be888d5918572377117d36de736dd79784a54f4a9870b3e7575dc66.json"
  - ".sqlx/query-b95abaa6170b1dddfc84415f18cc427b7b90e6ae80ed351bec9de9a64538b7ad.json"
  - ".sqlx/query-be960f30dc2f0cf4420679420265f803996ee7e00277b60f96d6c7e5994275ee.json"
  - ".sqlx/query-e6fecd74eb164b652a0e2fcd1f097d5a734b4fe55fc3395fc55c23e7030a6db7.json"
  - "crates/macro_db_client/migrations/20261119053512_in_progress_user_link_identity_release.sql"
  - "crates/macro_db_client/src/in_progress_user_link.rs"
  - "crates/macro_db_client/src/in_progress_user_link/test.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/internal/remove_link.rs"
  - "services/authentication_service/src/api/internal/remove_link/test.rs"
  - "services/authentication_service/src/api/oauth2/google.rs"
  - "services/authentication_service/src/domain.rs"
  - "services/authentication_service/src/domain/google_identity_links.rs"
  - "services/authentication_service/src/domain/google_identity_links/test.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/google_identity_links.rs"
  - "services/authentication_service/src/outbound/google_identity_links/test.rs"
  - "services/authentication_service/src/server.rs"
  - "services/email_service/src/outbound/inbox_connection/links.rs"
  - "services/user_link_cleanup_handler/README.md"
severity: user-facing
source: enriched
---

# fix(auth): release the Google identity a refused Gmail connect linked

[#11453](https://github.com/macro-inc/macro/pull/11453), merged 2026-11-19.

## Symptom

Connecting a mailbox could fail with No Gmail grant after an earlier attempt on another account was refused or left unused.

## Root cause

The failed attempt could leave behind the provider identity link it had created, preventing a later account from linking the same mailbox.

## Fix

`in_progress_user_link.rs` and the associated migration record identity-link ownership and refusal state. Authentication cleanup releases links created by unsuccessful attempts and retains those attempts until cleanup can finish.

## How it was found

_not recorded_

## Prevention

`crates/macro_db_client/src/in_progress_user_link/test.rs` and the authentication service's identity-link and remove-link tests cover tracking and release.

## Prior art

None found.
