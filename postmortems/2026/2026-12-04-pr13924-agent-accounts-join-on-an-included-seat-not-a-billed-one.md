---
pr: 13924
title: "fix(teams): agent accounts join on an included seat, not a billed one"
date: 2026-12-04
area: "teams"
crates:
  - "teams"
  - "web"
paths:
  - ".sqlx/query-72962c1c5f5f127667650f46140f090f3d37da8f5136f8fbcd425eb809a8c64e.json"
  - ".sqlx/query-940af38d0e018c76cf74410b55baa3e223deeca274d4c82ca442668b4d05b403.json"
  - ".sqlx/query-9584039819bb2de2102d68f52c1c6faa3b0fe4dde467b4541692b6a426f7c0cc.json"
  - "apps/web/src/features/settings/Billing.tsx"
  - "docs/agent-guide/settings.md"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "crates/teams/src/domain/team_service.rs"
  - "crates/teams/src/domain/team_service/test.rs"
  - "crates/teams/src/domain/team_service/test/team_agent.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "crates/teams/src/outbound/team_repo/test.rs"
severity: user-facing
source: written
---

# fix(teams): agent accounts join on an included seat, not a billed one

[#13924](https://github.com/macro-inc/macro/pull/13924), merged 2026-12-04.

## Symptom

A team that invited an agent account by email was billed a paid seat for it,
and its Billing card counted the agent among its users and seats.

## Root cause

Agent accounts (`"User"."isAgent"`) can be invited like people. Accepting
(`TeamService::join_team`) always admitted with `SeatBilling::Billed`, and
`accept_team_invite` wrote `team_user.seat_included = false`, so
`admit_member` added a Stripe seat and every later reconcile
(`get_billable_team_members`, `billable_seat_count`) counted the agent. The
invite link and domain auto-join did the same. Only Macro's own agent
teammates (`add_team_agent`) asked for an included seat; nothing looked at
the joining account. The web summary counted every member.

## Fix

Both membership inserts now set `seat_included` when the joiner's account is
an agent (`EXISTS` on `"User"."isAgent"`, returned from the insert), and the
service admits with the seat billing the row records, so no seat is billed or
taken back on undo. `remove_user_from_team` now refuses only agent teammates
(a `team_agents` row), since an included seat no longer implies one. The
Billing summary skips agent accounts. Existing billed agents are left as they
are, so their Stripe seat is still released when they are removed.

## How it was found

A user report of an agent shown as a billed seat, traced through the join
code.

## Prevention

`crates/teams` repository tests prove an agent account gets an included seat
by invite and by direct join, and service tests prove neither path (nor a
failed join's undo) touches the Stripe seat count, while the existing join
tests keep billing a person.

## Prior art

- [#13165](https://github.com/macro-inc/macro/pull/13165): sent every join through `admit_member` under the billing guard; this fix decides the seat once, where the membership row is written, for all join paths.
- [#6699](https://github.com/macro-inc/macro/pull/6699): left each join path deciding billing on its own, which is how the invite paths missed agent accounts.
- [#12928](https://github.com/macro-inc/macro/pull/12928): agent teammate removal releases its seat idempotently; removing an included seat still skips Stripe.
