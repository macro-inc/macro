---
pr: 1137
title: "fix(passwords): skip the vault provider when deleting a team that never had a vault"
date: 2026-12-12
area: "passwords"
crates:
  - "passwords_core"
  - "passwords_outbound"
  - "macro_db_client"
paths:
  - "crates/macro_db/macro_db_client/migrations/20261212002456_password_team_lifecycle_purged_at.down.sql"
  - "crates/macro_db/macro_db_client/migrations/20261212002456_password_team_lifecycle_purged_at.up.sql"
  - "crates/passwords/passwords/core/src/ports.rs"
  - "crates/passwords/passwords/core/src/service/lifecycle.rs"
  - "crates/passwords/passwords/core/src/service/vault_setup/test.rs"
  - "crates/passwords/passwords/outbound/src/postgres.rs"
  - "crates/passwords/passwords/outbound/src/postgres/test/vault_setup.rs"
  - "crates/passwords/passwords/tests/support/fakes.rs"
  - "docs/design/passwords.md"
  - "postmortems/2026/2026-12-12-pr1137-skip-the-vault-provider-when-deleting-a-team-that-never-had-a-vault.md"
severity: user-facing
source: written
---

# fix(passwords): skip the vault provider when deleting a team that never had a vault

[#1137](https://github.com/macro-inc/macro-internal/pull/1137).

## Symptom

Deleting an account failed for anyone who owned a team. The login was gone, but the Macro account, its team and its data stayed, and the `user.delete.complete` webhook answered 500.

## Root cause

Account deletion deletes the person's teams, and team deletion asks DSS to purge the team's password vault (`PasswordService::purge_team`). The purge required a working vault provider for every team. A team whose automatic vault setup never finished made it ask the provisioner whether the setup had created a namespace; when OpenBao refused the provisioner login, the purge answered `Unavailable`, the team cleanup aborted the deletion (by design since #7401), and the webhook failed. Teams whose setup was still pending held no password data at all, so the provider was not needed to delete anything of theirs.

## Fix

`purge_team` reads the vault setup state and whether the team holds any item, write intent or verification-code seed under the team lease. For a setup that never finished and holds nothing it no longer requires the provider: it closes the team fence, still asks the provisioner and erases a namespace it reports, and when the provisioner cannot answer it deletes the metadata anyway and records `namespace_unverified`. A team with a ready vault still needs the provider. A finished purge records `purged_at` on the closed-team fence, so a team deletion retried after a later step failed returns at once instead of asking the provider about a vault whose metadata is gone, and a closed team never requests a new setup, so an agent's late write cannot recreate a namespace that retry would skip. Accounts whose delete webhook already failed are not finished by this change: FusionAuth never redelivers the event.

## How it was found

Production traces of the failed delete webhooks: DSS's `passwords.team.purge` failed in `passwords.vault.namespace_exists`, whose provisioner login OpenBao refused.

## Prevention

`purge_deletes_an_empty_unfinished_setup_while_the_provider_is_unreachable` fails on the old purge, checks that a retried purge needs no provider, and that a setup holding a staged verification-code seed still refuses. `a_closed_team_never_requests_a_new_vault_setup` fails without the closed-team guard. The Postgres adapter test checks that `team_purged` turns true only once the metadata purge commits and that a closed team gets no setup request.

## Prior art

- [#7405](https://github.com/macro-inc/macro/pull/7405) (`2026-10-05-pr7405-keep-team-cleanup-retry-safe-during-account.md`): team cleanup steps must stay idempotent so a retried account deletion can resume; the `purged_at` marker keeps the vault purge retry-safe without the provider.
- [#7401](https://github.com/macro-inc/macro/pull/7401) (`2026-10-02-pr7401-clean-up-teams-and-use-the-fleet-wide-internal.md`): a failed team cleanup aborts the account deletion with 500; kept, and the vault purge stops failing where it has nothing to erase.
- [#10892](https://github.com/macro-inc/macro/pull/10892) (`2026-11-19-pr10892-say-when-a-team-s-vault-isn-t-set-up.md`): distinguishes a vault that was never set up from an unavailable provider, the same distinction the purge now makes.
