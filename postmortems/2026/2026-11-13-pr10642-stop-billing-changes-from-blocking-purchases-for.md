---
pr: 10642
title: "fix(computers): stop billing changes from blocking purchases for minutes"
date: 2026-11-13
area: "computers"
crates:
  - "agent_harness_service"
  - "authentication_service"
  - "hosted_runtimes"
  - "sdk"
  - "teams"
  - "web"
paths:
  - "apps/web/src/features/settings/computers/core/computer-display.ts"
  - "apps/web/src/lib/service-clients/service-auth/generated/schemas/setupStep.ts"
  - "apps/web/src/lib/service-clients/service-auth/openapi.json"
  - "crates/hosted_runtimes/AGENTS.md"
  - "crates/hosted_runtimes/src/domain/fakes.rs"
  - "crates/hosted_runtimes/src/domain/models.rs"
  - "crates/hosted_runtimes/src/domain/operator.rs"
  - "crates/hosted_runtimes/src/domain/operator/test.rs"
  - "crates/hosted_runtimes/src/domain/ports.rs"
  - "crates/hosted_runtimes/src/domain/service.rs"
  - "crates/hosted_runtimes/src/domain/service/billing.rs"
  - "crates/hosted_runtimes/src/domain/service/test.rs"
  - "crates/hosted_runtimes/src/domain/service/test/comped.rs"
  - "crates/hosted_runtimes/src/outbound/pg.rs"
  - "crates/hosted_runtimes/src/outbound/pg/test.rs"
  - "crates/teams/AGENTS.md"
  - "crates/teams/src/outbound/customer_repo/billing.rs"
  - "crates/teams/src/outbound/customer_repo/item_changes.rs"
  - "crates/teams/src/outbound/customer_repo/item_changes/test.rs"
  - "docs/architecture/macro-computers.md"
  - "packages/sdk/generated/auth/types.gen.ts"
  - "packages/sdk/specs/auth.json"
  - "services/agent_harness_service/src/computers.rs"
  - "services/authentication_service/src/api/swagger/test.rs"
  - "services/authentication_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(computers): stop billing changes from blocking purchases for minutes

[#10642](https://github.com/macro-inc/macro/pull/10642), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

On dev, releasing a computer and buying another a couple of seconds later
left the purchase waiting on billing for about six minutes, with the UI
showing "Creating the computer" the whole time. Three things combined:

- The removal opened its Stripe item change and left it pending: its sender
  went away while the harness pool was timing out. The subscription guard
  refuses every other change while a pending one is younger than
  `PENDING_SETTLE_AFTER` (5 min), so the purchase's add was refused with
  `ItemChangeInFlight`.
- The removal's own retries were refused too: they used a new key per attempt
  (`computer-remove:{effect}:{attempt}`), and the guard only lets the caller's
  own key through.
- Pool timeouts in the harness were logged as `computer pass failed` errors,
  and the status showed the first fleet step while the real blocker was
  billing.

## Fix

**Retries keep their key.** `RemoveBillingItem` sends its removal as
`computer-remove:{effect}:{generation}`. Every retry uses the same generation;
it moves to the next one only after that generation definitely did not apply
(abandoned), and a generation that applied ends the effect. Existing rows
stay valid, since old attempt numbers are generations. The other item-change
callers already had stable keys: the purchase (`computer-add:{id}`), undo and
restore (per cancellation, attempt advanced only past a finished key),
compensation (per item) and stray removal (per snapshot). Seat and plan
changes send no idempotency key and take no receipt, so the guard never
waits on them.

**A pending change whose sender is gone no longer blocks for 5 minutes.**
The guard is a Postgres advisory lock that the sender holds for the whole
send. So when another caller holds the guard and still sees a pending row,
nothing of ours is sending it anymore. The only open question is whether
Stripe is still running the first request. Instead of waiting out the
window, the guard now sends the row's exact stored request again under the
row's own `Idempotency-Key` (`finish_in_flight_locked`). For one key, Stripe
runs the request at most once:

- a first request that finished answers with its saved result, so the
  outcome is learned (succeeded, or declined → `payment_failed`);
- a first request still running answers 409, and the guard refuses with
  `ItemChangeInFlight` as before;
- a first request that never arrived runs now. This is the change its owner
  was retrying anyway, and the owner then finds the receipt settled.

This cannot double-charge. The body and key are the stored ones, the marker
is checked first, and only rows younger than 5 minutes are replayed (well
inside Stripe's 24-hour key retention). Older rows are settled by the marker
as before. Any other answer keeps the old refusal. I chose this over a
sender lease or heartbeat: a lease only says our sender is gone, which the
advisory lock already tells us. It cannot say whether Stripe is done, and
the idempotency key can. It also needs no schema change.

**Pool timeouts are transient.** `PgComputerError` maps
`sqlx::Error::PoolTimedOut` to a domain marker, `ports::StorageUnavailable`
(`ComputerError::is_storage_unavailable`). A fleet effect or billing removal
that hits it returns its lease without spending an attempt, so a busy
database never fails a computer or abandons a removal. The harness passes

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/10642)._

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
