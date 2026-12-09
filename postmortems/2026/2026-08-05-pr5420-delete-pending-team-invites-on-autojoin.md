---
pr: 5420
title: "fix(teams): delete pending team invites on autojoin"
date: 2026-08-05
area: "teams"
crates:
  - "teams"
paths:
  - ".sqlx/query-6a17ce198d5a019a9d0a5e0bcb8cad99745bdd22ed1b3f20a5449a5d81f426f9.json"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "crates/teams/src/outbound/team_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(teams): delete pending team invites on autojoin

[#5420](https://github.com/macro-inc/macro/pull/5420), merged 2026-08-05.

## Symptom

A pending invitation could remain after the invited user joined a team automatically.

## Root cause

The direct-add method in `crates/teams/src/outbound/team_repo.rs` inserted membership and updated seats without deleting the matching invitation.

## Fix

The method deletes the pending invitation for the joined team and normalized user address within the membership transaction. The behavior is recorded on the domain repository trait.

## How it was found

_not recorded_

## Prevention

`crates/teams/src/outbound/team_repo/test.rs` extends `test_add_user_to_team` to verify the invite exists before direct add and is absent afterward.

## Prior art

None found.
