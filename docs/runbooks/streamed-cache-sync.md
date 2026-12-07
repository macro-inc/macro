# Streamed cache sync alerts

Runbook for the monitors in
[`monitors/soup-sync-stream.ts`](../../infra/stacks/monitoring/monitors/soup-sync-stream.ts).
How the sync works, and every span field and metric named here, is in
[the architecture doc](../architecture/streamed-cache-sync.md). None of these
monitors page; they notify the rollout channel.

## Switches

- **Server kill switch:** turn the PostHog flag `disable-soup-sync-stream` on.
  Every DSS task reads it within 30 s and answers new streams with 403;
  clients sync by paging for the rest of that sync. Streams already open run
  to their end (at most 5 minutes). Turn it off again to let clients stream
  on their next sync; they come back gradually, as their syncs restart.
- **Client rollout flag:** `enable-streamed-cache-sync`. Turning it down
  reaches an open, visible tab in about 5 minutes. Every client turned off
  runs a full paged backfill unless it holds a paged checkpoint, so when the
  cause is load, step it down by percentage rather than to zero.

Use the server switch first when the stream endpoint itself is the problem
(errors, database load from stream pages); it acts in 30 s and on hidden tabs
and desktop windows too.

## Stream request errors

The stream route returned errors (`trace.http.server.request.errors` on
`post_/dss/items/soup/graphql/stream`).

1. **Which status.** Group the route's spans by `http.status_code`. A full
   stream table is 429, not an error; 409 means a client opened a second
   stream for one user.
2. **The cause.** Errored `soup.sync_stream` spans carry `sync.end_reason`
   and the last failed lane; "soup sync stream lane catalog is invalid" means a
   lane of the deployed catalog does not build (a bad deploy: roll back).
3. **Database.** Compare with macro-db CPU and connections; the page spans'
   `graphql.execute` children (`graphql.sync_stream.<operation>`) show which
   lane's statements are slow.

## Stream slots full

A DSS task held its most open streams (`MAX_STREAMS_PER_TASK`) and answered
429. Clients wait `Retry-After` and, after 5 minutes busy, page instead.

- `soup_sync.streams.open` and `soup_sync.page_slots.used` by task show
  whether one task or all are full. One task: check the load balancer's
  spread. All: more streaming users than the fleet serves; add tasks or step
  the rollout down.

## Budget refusals

Users spent their stream budget (`@sync.budget`: `starts` at 30 a minute,
`page_time` at 30 minutes of page time an hour).

- Many users at once on `page_time`: pages are slow for everyone; look at
  page duration by lane.
- A few users with many refusals: a client that restarts its sync in a loop.
  Find them by the opaque `sync.viewer_id` on `soup.sync_stream` and their
  `sync.session` values; a client stuck in a loop falls back to paging after
  three stops.

## Lane failing

One lane fails for many users (`@sync.lane`). `@sync.error:"page timed out"`
means its statements exceed the 45 s page timeout (Postgres also stops a
stream's Soup list statement at 45 s, so it does not run on after the page
gave up); lane lists start small and
grow only after fast statements, so this points at the query, not the chunk
size. Look at that lane's `soup.lane_list.fetch` spans (`sync.chunk`,
`sync.fetched`) and the `graphql.execute` of its pages. A lane failing on
every stream is left out of the pass after three failures and retried next
pass; its records go stale meanwhile.

## Budget store unavailable

DSS could not reach Redis for the budget within 250 ms, so streams run
uncharged (`soup_sync.budget.unavailable`, `sync.budget_unavailable` on the
stream span). The budget fails open by design; fix Redis. While it lasts the
per-user limits do not apply.

## Page-turn wait high

Pages wait long for one of a task's 8 page slots (`sync.wait_ms`). Tasks have
more streaming users than their slots serve, or pages got slow. Check
`soup_sync.turns.waiting` and page duration together: long pages and long
waits is database pressure; short pages and long waits is too many streams
per task. Pages waiting for a database connection show in the `sync_stream`
pool's `db.client.connection.wait_time` and `db.client.connection.used`.

## Streams ending at their deadline

Streams reached their 5-minute limit or the user's page-time budget
(`end_reason:deadline`). Clients resume from saved state, so syncs still
finish, more slowly. Same checks as the page-turn wait.

## Streams ending in error

A frame failed to encode (`end: error`; log "soup sync stream frame failed to
encode"). This is a server bug: the trace shows which lane and page.

## Client passes failing

Client passes ended in `http`, `stream`, `stalled` or `write` (only clients in
the `enable-browser-otel` cohort report). Group by `platform` and `outcome`;
`cache.sync_failure_class` on the stream spans splits `stream` into
`network`, `decode`, `truncated` and `server_end`. `write` is the cache
failing to store pages: check the app version. Follow one sync across tabs and
the server by `cache.sync_session` (client) and `sync.session` (server).
To watch one client's sync live, a staff account opens Settings → Debug: in
any tab it lists each pass's lanes in load order with the state the cache
saved (done this pass, in progress with its pages, done earlier, not
started), and in the leader tab also the mode, the stream or wait in
progress and the session id to search traces by. Recent streams and earlier
sessions survive a reload.

## Clients falling back to paging

Clients handed over to the paged backfill, by `fallback_reason`:

- `server_refused` with `cache.sync_refused_status` 403: the kill switch is
  on. 426: clients whose cache engine speaks a protocol the server dropped.
  400: requests the server rejects (a client bug).
- `host_unsupported`: native builds without the stream commands.
- `repeated_stops`: syncs that stopped three times in a row (5xx, network,
  stalls). Check "Stream request errors" and "Client passes failing".
- `busy_too_long`: the server stayed busy (full tables, spent budgets) for
  over 5 minutes.
- `defect`: an unexpected error in the app's sync code; the web app's
  `Telemetry.error` log carries it. A bug to fix in the app.

`macro.soup_sync.client.paged_runs` shows the paged runs that follow and how
long they take.
