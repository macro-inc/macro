# source_items: enabling the projection

`source_items` is the listing projection soup can read flat pages from: one row
per (source, document/chat/project), kept current by triggers on
`entity_access`, `"Document"`, `"Chat"`, `"Project"` and `document_sub_type`.
`crates/soup/SOURCE_ITEMS_ROLLOUT.md` describes how it works; this runbook is
the order of operations. Each step is separately reversible, and nothing reads
the table until step 5. One deploy of this PR runs steps 1 and 2 back to back
(the migrations run in order); to space them out, deploy the index migrations
first.

| Step | Turns on | Costs | Undo |
| --- | --- | --- | --- |
| 0. Base migration (#7462) | nothing: table, read index, functions | none | none needed |
| 1. Read indexes (this PR, first two migrations) | `"Document"(owner, "updatedAt" DESC, id DESC)`, `"UserHistory"("userId", "itemType", "updatedAt" DESC, "itemId" DESC)` | one index build each, then one index insert per write | `DROP INDEX CONCURRENTLY` |
| 2. Enable migration (this PR, third) | triggers: every write maintains the rows of the items it touches | about +2 ms per item write, more WAL, commit-time locks | `SELECT source_items_remove_triggers()` (disables them) |
| 3. Backfill | rows for items untouched since step 2 | 10–40 min at production scale, load and WAL | rerun; or remove triggers and `TRUNCATE source_items` |
| 4. Audit | nothing | one long read snapshot | none |
| 5. Read flag | soup reads `source_items` | none on writes | `SOUP_SOURCE_ITEMS_ENABLED=false`, restart |

## Running the CLI

Steps 3 and 4 run `crates/source_items`' CLI. Nothing outside the VPC reaches
the databases, so it runs from the **source_items backfill and audit**
workflow (`.github/workflows/source-items.yml`): a Namespace job builds a
static binary from the workflow's commit and the in-VPC `db-migrator` runner
([runbook](db-migrator-runner.md)) runs it with the environment's database URL
from Secrets Manager (`macro-db-dev` or `macro-db-prod`). It runs only from
`main`, for either environment: the runner can read both environments'
database URLs.

```sh
gh workflow run source-items.yml --ref main \
  -f environment=prod -f command=status -f database=primary
# The run you just started: named after its inputs, dispatched by you.
gh run list --workflow source-items.yml --user "$(gh api user --jq .login)" \
  --limit 3 --json databaseId,displayTitle,createdAt,status
gh run watch <run id>
```

| Input | Values |
| --- | --- |
| `environment` | `dev`, `prod` |
| `command` | `status` (default), `backfill`, `audit` |
| `database` | `primary` (default), `replica`; `backfill` runs only on the primary |

The run stops before connecting unless the secret's URL names the
environment's instance (`macro-db-<env>.<id>.<region>.rds.amazonaws.com`) and
database `macrodb`, with no parameters but `sslmode`, `sslrootcert` and
`application_name`; TLS is at least `require`. `replica` connects to
`macro-db-<env>-read-replica` in the same domain, with the same credentials.
The CLI checks with `pg_is_in_recovery()` that each connection it opens
reached the server `database` names, and fails otherwise. Its session is
named `source_items` in `pg_stat_activity`, has a 1 h `statement_timeout`, and
sets `client_connection_check_interval = 10s`.

One run at a time, across both environments: a dev run and a prod run
together would hold both of the migrator runner's slots, and a deploy's
migration would wait for them. A dispatch while one runs waits, but GitHub
keeps only one waiting run: a third dispatch cancels the waiting one.
Dispatch the next step after the last one has finished.

`status` reads only the catalog and the control row, and prints the
maintenance state (triggers enabled, `maintained_since`, `backfilled_at`,
`source_items_exact()`), missing or invalid read indexes, logical
replication slots, estimated items and table size, the session's
`statement_timeout`, and the server's WAL position: on the primary the
position inserted, ending with `Backfill preconditions: met.` or the steps
still to do; on a replica the position replayed, how long ago the last
transaction it replayed committed (which also grows while the primary is
idle, so it is not the lag), `hot_standby_feedback` and
`max_standby_streaming_delay`.

To stop a run, cancel it (`gh run cancel <run id>`, or Cancel in the Actions
UI). The CLI is killed, the server stops its statement within about 10 s and
rolls back the open batch; batches already committed stay. Should a session
outlive that (the server checks the connection only while a statement runs),
find it, check it is the one the cancelled run opened (`backend_start` at the
run's start, `client_addr` the runner's), and end it:

```sql
SELECT pid, state, backend_start, client_addr, left(query, 60)
FROM pg_stat_activity WHERE application_name = 'source_items';
SELECT pg_terminate_backend(<pid>);  -- ends the session, rolling back its open batch
```

From a machine that reaches the database, the same CLI runs with
`DATABASE_URL` set:

```sh
cargo run --release -p source_items --features cli --bin source_items -- status
cargo run --release -p source_items --features cli --bin source_items -- backfill
cargo run --release -p source_items --features cli --bin source_items -- --on replica audit
```

## Before you start

- Run `status` on the primary: it checks the next two items.
- Check `source_items_read` (from the base migration) has `pg_index.indisvalid`
  true.
- Confirm no logical replication subscribes to MacroDB (RDS Blue/Green, DMS).
  The triggers are `ENABLE ALWAYS`, so they fire on a subscriber's apply worker
  too and conflict with replicated `source_items` rows. Run Blue/Green with the
  triggers removed (step 2's undo), then backfill and audit again.
- Pick a quiet window: step 2 locks the five tables briefly, step 3 adds write
  load for minutes.
- Note today's baselines to compare against: write latency on the five tables
  (Datadog APM `document_storage_service` save/create/share spans), RDS
  `ReplicaLag`, `WriteIOPS`, `TransactionLogsGeneration`, and for the RDS Proxy
  clients (`deleted-item-poller`, `document-text-extractor`)
  `DatabaseConnectionsCurrentlySessionPinned`.

## 1. Build the read indexes

Two `CREATE INDEX CONCURRENTLY` migrations, one statement each, outside a
transaction: they take SHARE UPDATE EXCLUSIVE, so reads and writes continue.
The `"Document"` index took 10.6 s for 5M documents on the synthetic copy
(expect about 35 s at 15M); the `"UserHistory"` one scales with its rows.
Only projected reads use them: the owner driver and view-time sorts.

Watch: the build in `pg_stat_progress_create_index`, and IO. Afterwards check
`pg_index.indisvalid` for both. An interrupted build leaves an invalid index
that `IF NOT EXISTS` skips: `DROP INDEX CONCURRENTLY` it outside a transaction
and rerun its statement.

Cost from then on: one more index insert per document save and per history
upsert, and a view's history upsert becomes a non-HOT update (6 µs, 4%, on the
synthetic copy). One main-path plan changes: a "completed by me" task filter
for one user measured 8 ms -> 56 ms.

Undo: `DROP INDEX CONCURRENTLY idx_document_owner_updated_live;` and
`DROP INDEX CONCURRENTLY idx_user_history_user_type_updated;`, outside a
transaction. Their migrations stay recorded as applied, so restoring them
takes a new migration.

## 2. Install the triggers

Ships as a migration that calls `source_items_install_triggers()` under
`SET LOCAL lock_timeout = '2s'`. The function takes SHARE ROW EXCLUSIVE on all
five tables in one `LOCK TABLE` statement and creates the triggers with
`CREATE OR REPLACE TRIGGER`, so it waits for writers but never for readers.
`LOCK TABLE` locks the tables one after another and the timeout bounds each
wait, so writes to a table it already holds can wait for up to four more
timeouts (8 s); it either gets every lock or fails and rolls back, and a failed
deploy is safe to retry. It installs 20 triggers and
holds the locks only for those catalog changes (27 ms on the synthetic copy
under write load). It also sets autovacuum on `source_items` to 2% of its rows.

To run it by hand instead (e.g. to retry outside a deploy):

```sql
BEGIN;
SET LOCAL lock_timeout = '2s';
SELECT source_items_install_triggers();
COMMIT;
```

Watch for 15 minutes:

- item and grant write latency: on the synthetic copy a save went 0.8 -> 2.8 ms
  and a create 1.4 -> 4.8 ms (4 clients, overloaded box), WAL per save
  1.5 -> 2.6 KB. A sustained doubling of p99 against the baseline is a reason
  to undo.
- `pg_stat_activity` waits on `source_items_mutex` (`wait_event_type = 'Lock'`,
  `wait_event = 'transactionid'` or `'tuple'`): normal is none or brief.
- errors with SQLSTATE `25000` (a writer under REPEATABLE READ or SERIALIZABLE)
  or deadlocks at COMMIT in service logs.
- proxy session pinning for the poller and the text extractor: the first write
  of each session creates temporary tables.

Undo: `SELECT source_items_remove_triggers();` under `SET LOCAL lock_timeout = '2s'`.
It disables the triggers, with the same SHARE ROW EXCLUSIVE locks as install, so
readers keep going. Writes return to their old cost at once. Reads stop trusting
the table in the same commit (`source_items_exact()` turns false), so even with
the read flag on soup goes back to the item tables. To re-enable, first set
`SOUP_SOURCE_ITEMS_ENABLED=false` and restart, then repeat steps 2–4, and turn
reads back on (step 5) only after the audits pass: the backfill alone makes
`source_items_exact()` true again, before any audit has run.

Writers that change many items in one transaction (migrations, scripts,
`UPDATE "Document" ...` over many rows, a large team share) now rewrite those
items' rows at commit while holding their buckets. Batch such changes in small
committed chunks while the triggers are on, and remove the triggers first for a
one-off mass update, then backfill.

DDL that takes ACCESS EXCLUSIVE on any of the five tables (a non-concurrent
index, `ALTER TABLE`, `VACUUM FULL`, pg_repack's swap) now also stalls the
commits of writers to the other four, because each commit takes ACCESS SHARE on
all five. Give such migrations a short `lock_timeout`.

## 3. Backfill

`command=backfill`, `database=primary` (see Running the CLI).

When it finishes with the triggers on throughout, it records the table as
backfilled, and only then do projected reads use it; otherwise it exits non-zero
and reads keep using the item tables. It rewrites every document, chat and project in 500-item batches through
`source_items_refresh`, which locks each batch's buckets as a commit does, so it
runs safely alongside writers. Each batch has a 200 ms lock timeout and retries
after a second; 30 failures on one batch stop the run. It does not keep a
cursor: an interrupted run restarts from the first id, which is safe (each
batch is idempotent) but repeats the work.

On the synthetic copy (5.9M items, 6.8M grants) it took 7.5 min alone and
17 min beside steady writes on an overloaded box, slowest batch 0.7 s; a
quieter run at production scale (12.6M items) took 9 min. Expect 10–40 min.
It writes about one row per grant (2.8 GB for 6.8M rows here) and the first
run creates one `source_items_mutex` row per item (347 MB for 5.7M here, about
1 GB at production scale). Writers to the inputs slowed by about 1 ms more
while it ran.

Watch: `ReplicaLag` (pause by stopping the process if it climbs past a few
seconds; resume by rerunning), CPU and `WriteIOPS`, and the same write
latencies as step 2. It logs `backfilled source items` with its kind (chats,
then documents, then projects), cursor and running total every 10 s, and
the running total as each kind finishes; `status` gives the estimated item
count to compare with. It ends with `Backfilled N item keys in …`, the WAL
position it ended at, and `Reads may now trust the table`, or exits non-zero
with the reason. Keep the WAL position for the replica audit.

Undo: stop the run (see Running the CLI). Rows written so far are correct;
the rest stay missing, which only matters once reads are on.

## 4. Audit

`command=audit`, once with `database=primary` and once with
`database=replica` (each environment has one read replica, which soup reads
from). Start the replica audit only after `status` on the replica shows it
replayed past the WAL position the backfill ended at: an audit of a replica
that has not replayed the whole backfill reports the rest as missing. On a
replica it first prints the position replayed before it began. It prints
`missing_or_wrong=N extra_or_wrong=N` with the server and the time it took. It compares the
whole table with its inputs in one read-only snapshot (63 s for 6.8M rows on
the synthetic copy) and exits non-zero unless both mismatch counts are zero. The long
snapshot holds back vacuum on the primary. On a replica it does too while
`hot_standby_feedback` is on (the MacroDB parameter group sets it; `status`
shows it and `max_standby_streaming_delay`); with it off, a hot-standby
conflict can cancel the audit instead: rerun it if so. Its sorts spill to
temporary files at the parameter group's 16 MB `work_mem`, which count against
the instance's free storage while it runs.

A non-zero count: rerun the backfill, then the audit. If it stays non-zero,
something writes `source_items` outside the triggers or the triggers were
removed; do not enable reads.

## 5. Enable reads

Set `SOUP_SOURCE_ITEMS_ENABLED=true` for one document storage canary and
restart it. Compare soup list latency (`soup.sql.fetch_decode` spans,
`soup.source_items.bound` for routing) and error rates with the other tasks for
a day, then roll out to the rest.

Undo: `SOUP_SOURCE_ITEMS_ENABLED=false` and restart. The triggers keep running;
remove them (step 2's undo) to drop the write cost as well. Removing them alone
also stops projected reads at once, without a restart: reads fail closed.
