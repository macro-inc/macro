---
pr: 12520
title: "fix(teams): keep user ids out of team membership spans"
date: 2026-11-30
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/src/domain/events.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/outbound/crm_enqueuer.rs"
  - "crates/teams/src/outbound/team_repo.rs"
severity: user-facing
source: enriched
---

# fix(teams): keep user ids out of team membership spans

[#12520](https://github.com/macro-inc/macro/pull/12520), merged 2026-11-30.

## Symptom

Team membership and invite spans could record email-based user IDs and an inviter's ID.

## Root cause

The tracing annotations automatically formatted user arguments and the full join method using Debug.

## Fix

Skip user-bearing arguments in `team_service.rs` and `crm_enqueuer.rs`. Record just the join method variant using `IntoStaticStr` in `events.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
