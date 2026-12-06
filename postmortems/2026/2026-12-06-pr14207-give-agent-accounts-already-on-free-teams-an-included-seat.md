---
pr: 14207
title: "fix(teams): give agent accounts already on free teams an included seat"
date: 2026-12-06
area: "teams"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261206003048_agent_accounts_take_included_seats.sql"
  - "crates/macro_db_client/tests/agent_accounts_take_included_seats.rs"
severity: user-facing
source: written
---

# fix(teams): give agent accounts already on free teams an included seat

[#14207](https://github.com/macro-inc/macro/pull/14207).

## Symptom

Agent accounts were charged as team seats. #13924 stops new joins from
billing them, but agent accounts that had already joined still held a
billed seat: one on a paying team, and a dozen on free teams that would
each be charged a seat the moment their team started paying.

## Root cause

`team_user.seat_included` records whether the team subscription bills a
member's seat, and every join path wrote `false` for agent accounts
(#13924's root cause). Fixing the join paths changed only rows written
after it; the rows already written kept `false`, and checkout's
`billable_seat_count` counts every member whose seat isn't included.

## Fix

A migration marks the seats of agent accounts (`"User"."isAgent"`) included
on teams with no seats in Stripe (not paying, not enterprise, no
subscription), where nothing was billed and nothing has to be taken back.
The paying team's billed agent seat is corrected by hand together with its
Stripe quantity, so the database and Stripe never disagree.

## How it was found

Counting, read-only on the production replica after #13924, the agent
accounts whose `team_user` row still had `seat_included = false`, grouped by
whether their team pays.

## Prevention

The migration's test pins which rows change: agents on free teams only,
never people, and never a team that pays, is enterprise, or still has a
subscription. A fix that changes how a row is written now also asks
whether the rows already written need the same change.

## Prior art

- [#13924](https://github.com/macro-inc/macro/pull/13924): the join-path fix
  this completes; it left existing rows alone on purpose, so that removing
  a billed agent still releases its Stripe seat.
- `20261206000000_hosted_runtime_harness_backfill.sql`: the same idempotent,
  `lock_timeout`-bounded backfill shape.
