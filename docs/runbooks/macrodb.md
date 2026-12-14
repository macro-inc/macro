# MacroDB alerts

Runbook for the `macro-db-prod` and `macro-db-prod-read-replica` monitors in
[`monitors/macrodb.ts`](../../infra/stacks/monitoring/monitors/macrodb.ts), and the
cloud-storage-service pool monitor in
[`monitors/storage-pool.ts`](../../infra/stacks/monitoring/monitors/storage-pool.ts). Since 2026-10-28 the
primary is a `db.m9g.8xlarge` and the read replica a `db.m9g.2xlarge`
(`infra/stacks/macrodb/Pulumi.prod.yaml`); figures below that predate the
resize say so.

Start in three places:

1. **Performance Insights** for the instance (RDS console → the instance →
   Monitoring → Database load). Group by waits, then by SQL, to see what the
   active sessions are doing.
2. **Datadog Database Monitoring** for `macro-db-prod` (Query Metrics, Query
   Samples, and the blocking queries view).
3. **Recent deploys and queue backlogs.** Most overloads have started with a
   deploy, a backfill, or a queue draining all at once. Check the ECS service
   events and the SQS monitors in the same window.

## Memory

Freeable memory and swap alerts. Every Postgres backend keeps several MB of
private memory, about 14 MB per connection under prod load, so memory falls as
connections rise. The OS page cache shrinks first; once it is gone the
instance swaps and every query slows.

- Check `aws.rds.database_connections` against the same window. If connections
  climbed, find which services added them (see [Connections](#connections)).
- Check swap (`aws.rds.swap_usage`). Sustained swap above a few GB means the
  instance is out of memory, not just low on cache.
- Levers: lower the pool size of the service that grew; pause backfills; as a
  last resort fail over or resize the instance (a resize restarts it).

## Load

Database load (average active sessions) relative to vCPUs, CPU, and disk read
latency. Load above the vCPU count means sessions are queueing for CPU, locks
or IO.

- In Performance Insights, the top wait event says which: `CPU`, `Lock:*` /
  `LWLock:*`, or `IO:*`.
- If lock waits dominate, go to [Locks](#locks).
- If one query dominates CPU, find its caller from the query sample's
  application name and the APM span with the same statement.
- Levers: pause the backfill or worker driving the load; roll back the deploy
  that introduced the query; add the missing index in a follow-up.

CPU saturated (Grafana `macrodb-primary-cpu-saturated`, notify only) fires
when every minute of five on the primary is at least 90% and resolves once
five minutes stay under 80%: the five-minute warning before the 15-minute CPU
page. Hundreds of copies of one query with `LWLock:BufferMapping` waits was the
November 9 shape.

## Dev memory

Grafana rules `macrodb-dev-freeable-memory` (freeable memory at most 512 MiB
for five minutes) and `macrodb-dev-swap` (swap at least 1 GiB for five
minutes) on `macro-db-dev` and its read replica. They notify GoAlert, never
page. At this level the dev instances have killed Postgres backends,
crash-recovered and lost replication, and WAL held for the broken replica then
filled the disk.

- Check connections on the instance (`aws.rds.database_connections`, or
  CloudWatch `DatabaseConnections`): dev services share it, and a service
  with a large pool or a leak takes the memory.
- Check replication: a crash recovery on the primary can leave the replica
  behind and WAL accumulating (`aws.rds.replication_slot_disk_usage`).
- Levers: restart or scale down the service holding the most connections;
  lower its pool; resize the dev instance if the load is real.

## Connections

Connection count on the primary or replica. Each ECS task opens its own pool,
so connections scale with task count times pool size.

- Group `postgresql.connections` (Database Monitoring) or Performance Insights
  sessions by application or user to see which service holds them.
- Check whether a service scaled out (`aws.ecs.service.running`) or a pool
  setting changed in a recent deploy.
- Levers: lower that service's pool maximum or task count. RDS Proxy is not a
  quick fix: moving a service onto it has caused pool timeouts before.

## Replica lag

The read replica is behind the primary. GraphQL Soup reads go to the replica,
so users see stale lists and items they just created go missing.

- Check primary write volume and WAL (`aws.rds.transaction_logs_generation`)
  and replica CPU and IO. Lag usually follows a write burst on the primary or a
  long query on the replica holding back replay.
- Look for long-running queries on the replica in Database Monitoring.
- Levers: stop the write burst (often a backfill); cancel the long replica
  query.

## I/O credits

Instance I/O credits (`EBSIOBalance%`) are draining on one instance. Three
limits are easy to confuse:

- **Instance I/O credits.** Each instance class sustains a baseline of read
  plus write IOPS and bursts above it by spending `EBSIOBalance%`. This alert.
  At zero the instance is held to its baseline whatever the volume allows. The
  baseline depends on the class: look it up for the class running now rather
  than reusing a number from an incident.
- **Provisioned storage IOPS.** The volume allows 12,000. It is not the limit
  here, and raising it does not help.
- **CPU credits.** Burstable classes only (`CPUCreditBalance`); these
  instances have none. CPU stays moderate through an I/O credit drain.

On 2026-10-27 the replica, then a `db.m9g.xlarge`, went from 99% to zero in
five and a half hours. Once at zero, IOPS sat flat at about 6,000, that
class's baseline, and disk queue depth and read latency
rose tenfold, active sessions reached 65 per vCPU and the replica fell 30
minutes behind for about two hours. That day the warning (70%) would have come
four hours before the balance reached zero and the critical (40%) two and a
half; a steady drain at the same average rate leaves a little over two hours
at 40%. Since the resize the replica has stayed at 99% and the primary, on a
class that reports no balance, is not covered.

- On the MacroDB alerts dashboard, check read plus write IOPS against the
  instance's baseline (the graph marks the volume's 12,000). A nightly burst
  at about 06:00 UTC is an hour long and cost the old class a few percent; a
  drain is hours above the baseline.
- In Performance Insights, `IO:DataFileRead` and `IO:BufFileRead` waits name
  the SQL doing the reads. Bytes rather than operations would show in
  `EBSByteBalance%`, which has not moved in any incident.
- Levers: cancel or bound the query doing the reads; move its callers off the
  replica while it recovers (on 2026-10-27 the balance refilled at about 12% an hour
  once IOPS were back under the baseline); a larger instance class raises the
  baseline, and a resize restarts the instance.

## Pool waits

cloud-storage-service took long to hand out a connection from one of its sqlx
pools (`primary`, or `readonly` for the replica). The alert names the pool.
Each task samples each pool every second and records a wait only when no
connection is idle, so the alert means the pool was exhausted. Its value is
the longest wait in each minute, averaged over 10 minutes: a brief wait does
not raise it, one probe that times out raises the warning, and the critical
needs the pool to stay exhausted. This is time queued inside the service before any SQL runs; slow SQL shows in
the `sqlx::query` slow-statement logs and Database Monitoring instead. Open the
[Search and database saturation](../../infra/stacks/monitoring/monitors/storage-pool.ts)
dashboard, linked from the alert, and decide which of two causes it is:

- **The database is slow**, so connections come back late. Active sessions per
  vCPU on that pool's instance are above 1 or its I/O credits are low, and task
  CPU is normal or low. On 2026-11-09 the primary ran at 11 sessions per
  vCPU for an hour while task CPU fell to 2%. Go to [Load](#load),
  [Locks](#locks) or [I/O credits](#io-credits).
- **The service is starved**, so its tasks hold connections they are not
  using. The busiest task's CPU is near 100% and the database is idle. On 2026-11-13 in dev one task sat at 95-99% CPU
  with one active query on the database. Find what is burning CPU (a large
  response, a retry loop); more tasks help, a larger pool does not.

If neither holds, a caller is holding connections across slow work; find the
longest `soup.pool.acquire` and request spans in APM. Probes that time out
read the pool's acquire timeout, about 30 s on either pool, so a flat line
there means nothing is getting a connection at all.

A starved task that still has idle connections does not raise this alert:
requests are slow but the pool is not the queue. It shows as task CPU and as
slow-acquire warnings on the same dashboard.

## Storage

The alerts track low free space and whether used storage is forecast to reach
90% of the autoscaling cap within two weeks. Check the live `MaxAllocatedStorage`
on both the primary and replica. At the cap RDS stops adding storage.

- Compare `aws.rds.free_storage_space` with
  `aws.rds.transaction_logs_disk_usage` and
  `aws.rds.replication_slot_disk_usage`: WAL held by a replication slot
  grows without bound.
- Otherwise find the tables that grew (`pg_total_relation_size` on the largest
  relations) and what started writing to them.
- Levers: drop an abandoned replication slot; stop the writer; increase
  allocated storage (online, but only once every six hours); raise
  `macrodb:max_allocated_storage` in `infra/stacks/macrodb/Pulumi.prod.yaml`.
- After both live limits have changed, update `MAX_ALLOCATED_BYTES` and the
  forecast message in `infra/stacks/monitoring/monitors/macrodb.ts`. Monitoring
  deploys on merge. Raising the forecast threshold first can hide a database
  approaching the old cap.

## Locks

Connections blocked on locks, or a transaction open for a long time.

- In Database Monitoring's blocking queries view, find the blocking session and
  its query. Advisory locks (`pg_advisory_xact_lock`) and tuple locks from
  concurrent updates of the same rows have caused past overloads.
- A long open transaction holds its locks and stops vacuum. The long-running
  transaction alert fires once the oldest transaction has stayed old for five
  minutes. Find it and its SQL in `pg_stat_activity` (`xact_start`,
  `state = 'idle in transaction'`) or Database Monitoring.
- A single sample of `postgresql.activity.xact_start_age` as old as the
  newest `notification-service` task, at about :09 past the hour, is not a
  transaction. notification-service's `LISTEN` connection (no
  `application_name`) briefly runs a server-side transaction while it delivers
  the `NOTIFY` burst from the hourly notification retention sweep. That
  transaction's `xact_start` is the connection's last statement, its `LISTEN`
  at task start. A fresh `backend_xmin` (thousands of transaction IDs old,
  not millions) shows it is not holding back vacuum.
- Levers: cancel (`pg_cancel_backend`) or terminate (`pg_terminate_backend`)
  the blocking session once you know what it is; stop the job that keeps
  starting new ones.
