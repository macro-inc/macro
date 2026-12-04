---
pr: 9553
title: "fix(monitoring): reduce long-running transaction monitor noise (alerts 615, 621)"
date: 2026-11-04
area: "monitoring"
crates: []
paths:
  - "docs/runbooks/macrodb.md"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/monitors/macrodb.ts"
  - "infra/stacks/monitoring/routing.test.ts"
severity: internal
source: backfilled
---

# fix(monitoring): reduce long-running transaction monitor noise (alerts 615, 621)

[#9553](https://github.com/macro-inc/macro/pull/9553), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

`[PROD] macro-db-prod long-running transaction` has fired every hour since
2026-10-29, including on-call alerts 615 and 621. Each time, one 15-second
sample of `postgresql.activity.xact_start_age` on the primary at about :09
jumps to 13–15 hours. The samples on either side stay under 8 seconds.

The spike is not a long-lived session. It is an artifact of
notification-service's `LISTEN` connection:

- `sample time - value` gives a fixed start time that lasts a day or more:
  10-29 03:28, 10-30 00:10, 10-31 16:02, 11-02 14:14, 11-03 00:19, 11-04 00:59
  and 03:19. Each one is the start time of a long-lived prod
  notification-service task.
- The spike's series is `db:macrodb, user:macrouser, app:` (no
  `application_name`). That is the pool `PgNotificationEventsReceiver` takes
  its `PgListener` from. The listener sends `LISTEN` once at connect and only
  receives after that.
- The hourly notification retention sweep, enabled in prod on 10-28, deletes
  up to 10,000 notifications. The delete trigger sends one `pg_notify` per
  notification. Today's sweep finished at 18:09:28, and the spike sample came
  at 18:09:39.
- While Postgres writes that burst to a client that reads slowly, the listener
  backend sits in a server-side notify transaction (`state = idle`,
  `wait_event = ClientWrite`). That transaction's `xact_start` is the
  connection's last statement, which is its `LISTEN`.
- During the spike, the series' `backend_xmin_age` is 3k–6k transaction IDs.
  A real 10-minute transaction on this primary holds about 100k, and a 14.8-hour
  one would hold millions. Vacuum is not held back.
- The ~22.8-hour transaction seen on the primary in the last day is the same
  artifact (the 11-03 00:19 task, last seen 11-03 23:09).

This was reproduced on PostgreSQL 14.24 (prod runs 14.22) using the repo's
delete trigger, the retention handler's batch SQL and pacing, a `LISTEN` client
that consumes slowly, and the Datadog agent's activity query. The listener's
`xact_start` equalled its `LISTEN` time in both sweeps, with an age of 96–284 s
and an `xmin` age of 13–2,447. A real transaction of the same age held an `xmin`
about 42,700 transaction IDs old. Outside the sweeps, `xact_start` was NULL.

## Fix

The monitor alerts on the lowest age over 5 minutes, not a 10-minute average.
A single sample can no longer trigger it. A transaction that stays open keeps
every sample high, and its age stays above 300 s for 5 minutes once it is
10 minutes old. Warning (300) and critical (1500) therefore fire at about
10 and 30 minutes of age.

```
before  avg(last_10m):max:postgresql.activity.xact_start_age{host:macro-db-prod*} by {host} > 1800  (warning 600)
after   min(last_5m):max:postgresql.activity.xact_start_age{host:macro-db-prod*} by {host} > 1500   (warning 300)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/monitoring/routing.test.ts`

## Prior art

_not recorded_
