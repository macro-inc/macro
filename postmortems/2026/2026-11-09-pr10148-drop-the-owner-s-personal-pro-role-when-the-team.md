---
pr: 10148
title: "fix(teams): drop the owner's personal Pro role when the team lapses"
date: 2026-11-09
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
severity: user-facing
source: enriched
---

# fix(teams): drop the owner's personal Pro role when the team lapses

[#10148](https://github.com/macro-inc/macro/pull/10148), merged 2026-11-09.

## Symptom

An owner could retain Pro features after the subscription moved to their team and lapsed.

## Root cause

The team webhook revocation removed team and seat roles but left the personal `professional_subscriber` role granted by the original checkout.

## Fix

In `team_service.rs`, remove the owner's personal Pro role when revoking team subscription permissions unless their customer still has an active or trialing subscription. This also preserves access when the lapse event is stale.

## How it was found

_not recorded_

## Prevention

`crates/teams/src/domain/team_service/test.rs` checks revocation without a live subscription and retention when one is still active.

## Prior art

None found.
