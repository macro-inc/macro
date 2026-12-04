---
pr: 6699
title: "fix(teams): let teammates join without membership caps"
date: 2026-09-21
area: "teams"
crates:
  - "teams"
paths:
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/inbound/axum_router.rs"
  - "crates/teams/src/inbound/axum_router/create_team.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(teams): let teammates join without membership caps

[#6699](https://github.com/macro-inc/macro/pull/6699), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Same-domain signups could create an account successfully but silently fail to join their company when the team reached a hardcoded member limit. Invitations and invite acceptance also enforced these limits, turning basic collaboration into an upgrade barrier.

This PR removes the five-member free limit and the old stage-plan membership caps across domain auto-join, invitations, and invite acceptance.

- Free teams can grow without subscribing. Joining a free team does not bill a seat or grant premium roles.
- Existing paid subscriptions retain their per-seat billing and premium entitlements; enterprise billing behavior is preserved.
- Domain matching, the auto-join toggle, admin-only invitation controls, duplicate-member handling, channel membership, contacts, join events, and rollback behavior remain in place.
- Remove obsolete capacity errors and upgrade-required messages, and document the membership flow and manual verification steps.

Regression coverage verifies a sixth free teammate can join through either path, invitations work past the old limits, paid and enterprise joins work past the old plan cap, and successful joins still produce their expected side effects.

Validation:
- `cargo test -p teams --lib --no-default-features --features inbound`: **142 passed** with `SQLX_OFFLINE` unset.
- `just check`: passed (Rust formatting and repository code rules).
- Full `cargo test -p teams --lib`: blocked by SQLx test-query compilation because a local `DATABASE_URL` is not configured. The database-backed suite still needs CI.
- Browser verification was not performed; this environment has no running local application/database stack.

Hexagonal boundary checked: membership, authorization, and billing policy remain in the team domain service. HTTP adapters only remove obsolete error mappings.

This applies to subsequent join attempts. It does not retroactively add accounts whose earlier automatic join was skipped. Existing payment failures can still reject a join; this change removes team-size-based rejection.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
