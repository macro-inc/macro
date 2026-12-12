# Streamed cache sync

The streamed cache sync fills the local cache database in the background, so
tasks, recent email, recent documents, channels and nearby calendar events can
be filtered, sorted and grouped locally. One streamed HTTP response carries every lane of a pass in priority order. The server owns the lanes: the
cache (the browser cache worker or the native cache plugin) names the pass and
sends its saved lane state, the server plans the stream's lanes from it and
declares each one before its pages, and cache-core decodes and writes them. So
lanes change with a server deploy, without an app release.

- Server: `crates/graphql/soup_sync_stream` (lane catalog, planning, lane loop,
  frames) mounted by
  `services/document_storage_service/src/api/graphql_soup/stream.rs`.
- Cache: `crates/local_cache/cache_core/src/sync.rs` and the hosts that drive it.
- App: the passes, retries and pacing in
  `apps/web/src/lib/queries/soup/sync/` (`stream.ts` runs them), started from
  `apps/web/src/lib/queries/soup/backfill.ts`.

## HTTP stream

`POST {dssHost}/items/soup/graphql/stream` (service route
`/soup/graphql/stream` on `document_storage_service`).

Request headers: `content-type: application/json`,
`accept: application/x-ndjson`, `x-macro-mail-cache-profile: <profile>`, the
caller's auth (cookies or `authorization: Bearer`), and the trace context.
Native hosts open each stream on a fresh HTTP client (a pooled connection
can be dead after sleep or resume), which also asks for gzip and decodes it.

Request body:

```json
{
  "protocol": 1,
  "pass": "first",
  "lanes": [
    { "id": "documents-recent", "resume": { "cursor": "…", "items": 500, "passStartedAt": "2026-11-02T11:00:00.000Z" } },
    { "id": "tasks", "watermark": "2026-11-01T09:00:00.000Z", "completedAt": "2026-11-01T09:02:13.000Z" }
  ],
  "calendar": {
    "timeZone": "Europe/Berlin",
    "coverage": [{ "kind": "timed", "start": 1793487600000, "end": 1796079600000 }]
  },
  "completedSince": "2026-11-02T11:00:00.000Z",
  "skipLanes": ["email-older"],
  "maxPages": 20,
  "client": { "session": "6f1c…", "stream": 3, "platform": "browser" },
  "queries": {
    "SoupBackfillSyncMinimalRows": "query SoupBackfillSyncMinimalRows($input: SoupInput!) {…}",
    "SoupBackfill": "query SoupBackfill($input: SoupInput!) {…} fragment …"
  }
}
```

- `protocol`: the sync protocol the client's cache engine speaks
  (`cache_core::sync::SYNC_PROTOCOL`); see [Protocol versions](#protocol-versions).
- `pass`: `first` or `second` (see [Load order](#load-order)).
- `lanes`: the cache's saved state of every lane that has run against it,
  as the engine stores it: `resume`, the server's checkpoint from the last
  written page of an unfinished pass, sent back unread; `watermark`, when the
  last completed pass started (server time); `completedAt`, when it completed
  (the client's clock). Lanes the server no longer runs are ignored.
- `calendar` (optional, absent while the app reads calendars over REST): the
  app's IANA time zone, and every span the cache holds calendar occurrences
  for, merged per kind (`timed`: UTC milliseconds; `allDay`: local days since
  1970-01-01; both end-exclusive).
- `completedSince` (optional): leave out lanes that completed at or after this
  time (the `completedAt` clock); retries and second-pass streams send their
  pass's start.
- `skipLanes` (optional): Soup lanes to leave out of this stream.
- `maxPages` (optional): stop the stream after this many pages.
- `client` (optional): the app's sync session (a UUID shared by every stream
  of one sync), the stream's index within it and the platform (`browser` or
  `native`). The server only records them on its stream span, so a bad sync
  can be found from the server side; an invalid field is dropped, never
  refused.
- `queries`: the document of every lane operation the client runs, by
  operation name, without client-only directives or whitespace
  (`apps/web/src/lib/queries/soup/sync/lane-queries.ts`). The server picks the
  lanes, their inputs and their order; the field selection is the client's
  own, so a page never holds a field the client's cache schema does not know,
  and a field the app adds to a fragment reaches synced records with the build
  that adds it. A lane whose operation is missing is left out (a lane newer
  than the client); see [Server rules](#server-rules) for what a document
  must hold.

### Planning

The server plans a stream's lanes from the pass's lane catalog
(`crates/graphql/soup_sync_stream/src/catalog.rs`), in load order:

- A lane with a `resume` continues its pass from that cursor, counting its
  `maxItems` over the whole pass.
- A completed hydrate lane (`watermark` and `completedAt`) runs again with
  only what changed since 10 minutes before its watermark
  (`CATCH_UP_OVERLAP`): an edit committed around the pass can carry an
  `updatedAt` just below the watermark.
- Pages read from the replica, so a pass's start (and so its lane's next
  watermark) is never later than what the replica has replayed: each stream
  start asks the replica once for its replay position
  (`outbound/replica_position.rs`, 250 ms timeout; `now` on a primary or a
  replica that has replayed all it received) and stamps fresh passes and
  calendar windows at `min(now, replay position)`. A lagging replica then
  costs a longer catch-up, never a missed row. When the position cannot be
  read the stream stamps `now` and records `sync.replica_position=unknown`.
- Membership lanes and lanes listed whole every run (`channels`,
  `email-shared`) start fresh; anything else does too.
- Calendar windows are the months the pass covers, nearest first, in the
  client's time zone, clamped to whole local days a day inside the range the
  calendar service materializes (`OccurrenceRange::historical_sync`, which the
  handler passes to the planner; the service rejects a read outside it when
  the page runs), without what `calendar.coverage` holds. They take what the 32-lane cap leaves; the
  farthest are dropped first and come back next run. A window is fetched whole
  each stream. A time zone the server does not know plans no windows.

Pages run like this:

- `soup` paging: items are `data.user.soup.items`, the next cursor
  `data.user.soup.nextCursor`; the next page's input is
  `{ continuation: { cursor, expand, emailView } }`, with `expand` and
  `emailView` copied from the lane's first input when it sets them
  (`LaneInput::carried`); the cursor carries the sort.
- `calendar` paging: items are `data.user.calendarOccurrences.nodes`; the next
  cursor is `endCursor` while `hasNextPage`; the next page's input is the first
  one with `after: endCursor`. A repeated cursor fails the lane.

### Server rules

- 401 without an authenticated user; 426 when the body names no protocol or
  one the server does not speak, checked before the rest of the body, and when
  it sends no lane documents; 400 for an invalid body (at most 256 saved
  lanes, 256 skipped lanes, 10,000 coverage spans, 64 lane documents and
  512 KiB of them) and for a lane document that does not run its lane: it must
  parse, name a query operation, and select exactly one Soup or calendar list,
  unaliased `user { soup(input: $input) }` (or `calendarOccurrences`), since
  stream pages run with fetch budgets `/soup/graphql` does not give; 500 when
  a lane of the server's catalog does not build.
- 403 when the server's kill switch is on: the service flag
  `disable-soup-sync-stream` (PostHog, read with the service identity and
  cached for 30 s in `stream/switch.rs`), checked right after authentication.
  Clients treat it like any refusal and page. A PostHog error or timeout
  leaves streams on; the local stack never reads it.
- 409 when the user already has a stream open on this server task; 429 with
  `Retry-After: 30` when the task already holds its most open streams
  (`MAX_STREAMS_PER_TASK`). It is back-pressure, not a server failure, so it
  is not a 5xx.
- 429 with `Retry-After` when the user's budget across streams and tasks is
  spent (`stream/budget.rs` in DSS, counted in Redis through
  `crates/platform/http/rate_limit`, one shared Redis connection): 30 stream starts a
  minute, and 30 minutes of page execution time an hour, waits for a turn
  excluded. Only a stream that can run counts a start (a 409 or a full table
  costs nothing). Each page's time is charged once, from when it got its turn
  until it gives the turn back, timeouts and failures included; the turn owns
  the charge, so a page the client hangs up on is charged as it is dropped; a page that does
  not fit ends its stream with `deadline` (lanes resume from their last
  `resume`) and takes what is left, so the next start is refused until the
  hour's window ends. When Redis cannot answer within 250 ms, streams run:
  the budget guards cost, not access, and that stream stops asking Redis.
  It applies in every environment.
- Open streams take turns. A task runs at most `PAGE_SLOTS` pages at once,
  whatever the number of open streams, and a freed slot goes to the waiting
  stream whose user's pages took the least time in the last 5 minutes (summed
  across that user's streams). Every user gets the same share of the slots'
  time, so a small sync, and the first pages of any sync, finish ahead of a
  long one. A stream that waits for its turn sends `waiting` every 10 seconds
  and keeps its place in line while it does.
- Each page runs through the same schema and request context as
  `POST /soup/graphql` (auth, mail cache profile, replica reads), with four
  stream-only differences:
  - Its Soup lists read the replica through the task's own sync stream pool
    (`graphql_soup::SyncStreamSoup`; at most 16 sessions per task in
    production, 8 in dev), whose sessions stop a statement at the 45 s page
    timeout. A page that timed out or lost its client gives back its slot,
    but sqlx does not cancel its statement; Postgres stops it, and the pool
    bounds what a task's streams run on the replica however many slots were
    given back. The page's other reads (permissions, properties, email
    content, calendar) and a `channelReads: PRIMARY` page's lists use the
    service's shared pools.
  - A timestamp-sorted Soup lane is fetched many pages per statement, and
    each page is the next slice of what was fetched, with the cursor a normal
    page would carry: a statement finds which of the user's items match once,
    not once per page. A lane's first statement fetches one page; each
    statement that took under 2 s lets the next fetch four times as many, up
    to 16,384 items for an ID-only lane (`items` selects only `__typename` and
    `id`) and 5,000 for any other (500 when the email leg is active, as it
    caps its pages; a lane statement reads up to 5,000 CRM contacts where a
    page reads 500), so a lane whose statements are slow keeps making
    progress a page at a time. A lane whose items select only `__typename`,
    `id` and `metadata`, as the membership listings do, reads CRM contacts
    without their company name, emails and phones. The ID cap is a trade-off:
    against a higher cap it takes about half the DSS memory and keeps each
    statement's sort in memory, but a 250,000-document ID lane needs about
    16 statements instead of 4 (16.3 to 17.3 s against 13.8 to 14.0 s per
    lane on the local MIX benchmark snapshot). No statement fetches more
    than the lane's `maxItems` and the stream's `maxPages` leave room for.
    Rows are stamped with their own statement's time; a list whose oldest
    unserved row with fields is over 30 seconds old is read again from the
    page's cursor with half the ceiling. Soup still returns an ID-only lane's
    items expanded, and each statement reads every item the user can access
    before it sorts, so its cost grows with the account, not the chunk: a
    statement for a 250,000-document account reads about 1.2M rows whatever
    its size, and a key-only listing that applies the lane's filters without
    expanding items is what removes it. A page that selects
    `frecencyScore` runs like any other.
  - Only the `email-content` lane's pages get a larger email-content budget,
    sized to its page: 200 threads and 4,000 requested messages per batch
    (`PageBudget` on the lane spec). Every other lane gets one operation's
    (20 and 100), so a document sent for any other lane loads no more email
    content than it could on `/soup/graphql`.
  - A Soup page loads its per-entity data in one batch per page instead of as
    each entity's fields ask: its entities' viewer permissions and properties,
    and its email threads' Mail projections and metadata
    (`SoupEntityEdges::prefetch_page`, which reads the selection itself). The
    permission and property loaders share one document-access read per page
    (`EntityAccessServiceImpl::for_one_query`).
- A page runs for at most 45 seconds and fails its lane past that; time spent
  waiting for a turn does not count. A stream starts no page after 5 minutes,
  waiting included, and ends with `deadline`.
- The next page runs only when the response body is read, so a slow reader
  slows the server and nothing buffers without bound. A closed connection stops
  the loop.
- Traced as one `soup.sync_stream` span (pass, saved and planned lanes, pages,
  items, bytes, time waited for turns, end reason, the opaque viewer id, the
  request's `client` fields as `sync.session`, `sync.stream_index` and
  `sync.client`, `sync.replica_position` and `sync.replica_lag_ms`,
  `sync.budget_unavailable`, and the last failed lane, recorded once at the
  end; an error span when a lane failed or the stream ended `error`) with a
  `soup.sync_stream.page` child per page (lane, page, time waited
  for its turn, items, `sync.page_outcome`: `ok`, `timeout`, `execution`,
  `response_errors`, `missing_field` or `cursor`, and `sync.listed` when it
  was served from a lane list), under the request's span, which adopts the
  app's `traceparent`. A lane-list statement is a `soup.lane_list.fetch` span
  (`sync.fields`, `sync.chunk`, `sync.fetched`, `sync.reread`). The stream,
  page and budget spans are measured (`_dd.measured`), and a page's
  `graphql.execute` resource is `graphql.sync_stream.<operation>`, so the
  `/soup/graphql` operation monitors leave stream pages out. Counts are recorded as integers. No query
  text, variables or content in telemetry.
- Metrics (meter `document_storage_service`): gauges
  `soup_sync.streams.open`, `soup_sync.page_slots.used`,
  `soup_sync.turns.waiting`; counters `soup_sync.stream.refusals` by `reason`
  (`already_open`, `full`, `budget`, `disabled`, `bad_request`, `protocol`) and
  `soup_sync.budget.unavailable`. Monitors are in
  `infra/stacks/monitoring/monitors/soup-sync-stream.ts`; the runbook is
  [streamed cache sync](../runbooks/streamed-cache-sync.md).

### Response

`200`, `content-type: application/x-ndjson`, one JSON object per line:

```
{"type":"lane","lane":"tasks","operationName":"SoupBackfillSyncMinimalRows","paging":"soup","kind":{"kind":"hydrate","members":true},"passStartedAt":"2026-11-02T12:00:00.000Z"}
{"type":"page","lane":"tasks","page":0,"variables":{...},"response":{"data":{...}},"items":500,"resume":{...}}
{"type":"laneDone","lane":"tasks","pages":12,"items":5800,"reason":"complete"}
{"type":"laneError","lane":"tasks","message":"..."}
{"type":"waiting"}
{"type":"end","reason":"complete"}
```

- `lane`: a lane the stream runs, sent before anything else of it (a page, or
  the `laneError` of a lane whose first page failed); a lane the stream never
  reaches is not declared. It carries the operation every page runs (the
  cache writes the pages with the document the request sent for it), the
  paging, what the cache does with the pages (`kind`:
  `hydrate { members }`, `membership { scopes, refetch }` or
  `calendar { coverage }`), and when its
  pass started. A hydrate kind says whether the cache records its items as
  members (`members`: true exactly for the lanes some membership listing of
  either pass names in its `scopes`, `catalog::lane_has_members`), and a
  membership kind whether a listed record the cache never received warrants
  a refetch (`refetch`; false for listings whose scopes are fetched whole
  every run). The engine reads either flag as `true` when a line leaves it
  out (what every lane did before the flags), so a newer engine still
  decodes an older server's lines.
- `page.variables`: exactly what the server executed for the page.
- `page.response`: the GraphQL response `POST /soup/graphql` would return.
- `page.resume`: what the cache sends back as the lane's `resume` to continue
  after this page; `null` on lanes that never resume (membership, listed whole
  every run, calendar) and when no further page of the lane follows in this
  stream.
- `laneDone.reason`: `complete` (no next cursor) or `maxItems`.
- A page whose response has errors or lacks the paging fields, or that could
  not run or timed out, is not sent: only `laneError` follows. The failed
  lane sends no `laneDone`, and the stream carries on with the next lane.
- `waiting`: the stream's next page has not had its turn yet; it carries
  nothing to apply.
- `end.reason`: `complete` (every lane sent `laneDone` or `laneError`),
  `maxPages`, `deadline` (the stream ran for its longest time; lanes resume
  from their last page's `resume`), or `error` (a frame could not be
  encoded). A stream that closes without `end` was interrupted.

## Protocol versions

The protocol number names what the cache engine sends and how it reads the
lines it gets: the request, the line types, their fields and what their values
mean. The cache engine owns it, because it is the part that decodes the stream:
the web app ships it in its Wasm, the native apps in their binary, which
reaches users only through a store release. The server lists the versions it
speaks in `soup_sync_stream::PROTOCOL_VERSIONS` and serves each client exactly
the version it sent. Version 1 is the only one so far.

- Lanes are the server's: adding, removing or changing one needs no new
  version while it uses the existing kinds and paging. Keep a lane's id (the
  cache's saved state and members key on it) and its operation's name. A
  changed lane's old `resume` checkpoints keep their cursor until that pass
  ends. A lane with a new operation runs only for clients that send its
  document, so it waits for the app build that adds it; the documents
  themselves (the fields) are the app's and change with it.
- A new line type that an older engine may skip needs no new version: engines
  skip line types they do not know (`SyncFrame::Unrecognized`), as they skip
  `waiting`. A new field on an existing line needs none either.
- Anything else is a new version: a request change, a new value for an
  existing field (an end or `laneDone` reason), a line an older engine must
  not skip, or a change in what a line means. Unknown values of known fields
  fail the stream.
- Raise the server's upper end, and deploy it, before any engine sends the new
  version. Raise its lower end only once no supported client sends the old
  one; until then the server keeps serving it.
- A client the server refuses (426) cannot stream through it and runs the paged
  backfill for the rest of the session, as on a host that cannot stream.
- The run arguments (`SyncStartArgs`) cross a release boundary too: an
  over-the-air web bundle passes them to the native engine of an older store
  build. Add only optional fields that older engines may ignore.

## Cache behaviour

A run is started with its arguments (`SyncStartArgs`: the pass and the
request's other fields; types in
`apps/web/src/lib/graphql-cache/sync-protocol.ts`, mirrored in
`cache_core::sync` with serde camelCase). `Engine::sync_begin` builds the
request from them, every lane's saved state and, for calendars, the cache's
coverage. The host sends it, then feeds the response bytes to cache-core,
which decodes lines and applies frames in order; a `lane` line adds its lane
to the run (a frame of a lane the stream has not declared breaks it). While the cache writes, the host keeps reading the
body into a bounded read-ahead buffer (16 MiB of received but unapplied bytes,
plus one chunk), so the server computes later pages during writes; when the
buffer is full the host stops reading and the server waits. The decoder also
holds the bytes of a line not yet complete (at most `MAX_SYNC_LINE_BYTES`,
64 MiB) and its parsed frame, so the bound is the read-ahead plus one line,
its copy and its frame. Every exit (end,
error, stall, stop, park, suspend) closes the connection; saved state only
reflects applied pages.

A host gives a connection up as `stalled` when the response, or the next bytes
of its body, take longer than 90 s (`SYNC_STALL_MS`, the native plugin's
`STALL_TIMEOUT`): a network path that went silent never fails by itself. Only
time spent reading counts, not time the host waits with a full buffer. A
healthy stream is silent for at most a page's 45 s plus one `waiting` interval,
so keep the limit above the server's `PAGE_TIMEOUT` + `WAITING_INTERVAL`.

Lane kinds:

- `hydrate`: each page is written with `Engine::sync_write_page`: normalized
  records merged with what is cached, the hosts' Soup projections, and the lane
  state in one storage transaction. It skips what only foreground writes need
  (response projection, field changes, dependency fan-out, new hot-tier
  entries); pending optimistic layers make it fall back to the general
  hydration write. When the lane is declared with `members`, every item's
  record key is recorded as a member of the lane. Lane state saves `resume`, page and item counts and
  `passStartedAt` with each page; a lane declared with another
  `passStartedAt` starts counting a new pass. On `laneDone` the lane is marked
  complete: `completedAt = now`, `watermark = passStartedAt`,
  `resume = null`.
- `membership { scopes, refetch }`: pages are not written; their item keys are
  collected in memory. On `laneDone` with reason `complete`, every key recorded
  as a member of a lane in `scopes` but absent from the collected set is
  deleted as a server cache deletion and removed from those lanes' members.
  Membership lanes always start fresh, never save a resume point, and take no
  `maxItems`.
- Unrecorded records: only a scope lane's page records a member, so a record
  cached before its listing existed (or by another read) and lost before a
  whole pass recorded it is never a member, and the server never names it
  again. The first `complete` run of a listing on a cache also has the host
  judge every cached record of the listing's types that is not a member
  (`SyncHooks::judge_unrecorded`), once (`judgedUnrecorded` in the listing's
  saved state); a listing cut short or failed judges nothing. The Soup host
  judges the CRM listings by their own filter over the local index
  (`crm::judge_unrecorded` in `soup_filter_cache_adapter`): it keeps a record
  the listing names, one whose cached facts the filter excludes (an archived
  company), one with a queued write, one whose cached `updatedAt` (a
  company's last interaction, a contact's last change) is within the
  catch-up overlap of the pass's start or missing (the listing may have
  missed it: created or changed after the scan passed its place, or read
  from a lagging replica), and a contact that shares a cached email with a listed
  one or has none cached; the engine also keeps what a confirmed edit
  fenced (the web fences records whose archive or restore it confirms), and
  deletes the rest like unlisted members. The counts are the lane summary's
  `judgment`, recorded on the stream span as `cache.sync_judged*`. A record
  judged wrongly comes back on its next read. Other listings are not judged:
  a document cached before the streamed sync and lost before its first whole
  pass stays.
- Catch-up refetch: a catch-up pass returns only records changed since the
  lane's watermark, so a record newly shared with the viewer (unchanged
  itself) never arrives through it. When a `complete` membership listing names
  a key that is not a member of any lane in `scopes`, and every one of those
  lanes has completed a pass, their `watermark` and `completedAt` are cleared,
  with `resume` and `passStartedAt` so a lane in the middle of a catch-up
  starts whole instead of resuming it, and the run result says `refetch`: the client runs the first pass once more
  at once, and the second pass that follows fetches the second-pass scopes
  whole. The scopes name every lane that hydrates the listed records, details
  included (`tasks-details`, `documents-details`), so each fetches the record.
  While a scope lane has not completed
  (`documents-recent` holds only the newest documents until `documents-rest`
  completes), its own pass still delivers the record, so nothing is cleared.
  Listings select each item's `metadata.createdAt`: a listed non-member
  created at or after every scope lane's watermark (the latest) was created
  after each of their passes started, so each lane's next catch-up brings
  it and it does not count. A missing or unreadable `createdAt` counts.
  A listing whose scopes are fetched whole every run (`email-shared-ids`,
  whose `email-shared` lists both windows each run, and `channels-ids`) is
  declared with `refetch: false`: a listed record outside the windows is
  expected, so it clears nothing and reruns nothing.
- `calendar { coverage }`: pages are written like `hydrate` (no members); the
  lowest watermark per `linkId` across pages is kept. On `laneDone` with
  reason `complete` the window is committed with the existing calendar commit;
  a window capped by `maxItems` merges only its watermark and covers nothing.

Rules:

- Each frame is applied as one engine call at background priority (the
  browser worker's hydration priority), and hosts schedule reads for open
  views between frames. A frame is a bounded amount of work, not always one
  write: a page that falls back to the general hydration write saves its lane
  state after it, and a membership lane's `laneDone` deletes in chunks of
  1,000. When such a frame fails after committing part of its work, the
  browser worker publishes a broad `cache-changed` at the engine's revision so
  open views still see it.
- A run writes only into the cache it began against. The engine keeps an
  in-memory reset epoch, renewed by `clear`, an account reset (a response for
  another account) and `external_reset`; `sync_begin` records it, and once it
  changes the run's next frame fails with `SyncStreamError::Superseded`
  without touching the cache. `sync_begin` also records the authority
  generation (a run begun before the cache had one adopts the first), so a
  permission transition supersedes the run the same way, on every host
  (`RunBasis`). A transition that retires records also renews the reset
  epoch, so even a run that would adopt its generation stops: its pages were
  read under the old access and it holds the lane state the retirement
  forgot. A new generation the run's own page makes without a reset
  (binding the account of an authority that already holds a policy) is
  adopted.
- A sync page never switches the cache's account. A page whose
  `data.user.id` differs from the account the cache is bound to ends the run
  with `Superseded` before writing; a page on an unbound cache binds it. A
  page without `data.user.id` refuses its lane, so every lane document
  selects `user { id }`. So
  only a foreground write can reset the cache to another account, and that
  path also clears the previous account's queued mutations. Hosts report a
  superseded run as `aborted`. The browser worker also aborts the run on
  `clear`, and the browser engine drops its run on `clear`, `physicalReset`
  and `close`.
- A sync does not write back over a confirmed edit. A page can be read on
  the server before the user's edit and applied after it (the host reads
  ahead while the cache writes, the second pass lists a year of mail again,
  and a stream begun just after the edit can read a replica that lags it),
  and it would put the old state back: a thread marked done back in the
  inbox. The engine fences the records each confirmed edit wrote
  (`engine/sync/fence.rs`): a settled optimistic mutation's records, any
  mutation response, records invalidated from outside the cache's writes
  (`invalidate_keys`, a push), and records the app fences around a REST edit
  (`fence_sync_records` through the host's `sync.fence`, sent before the
  request and again after it succeeds, from `queries/email/cache-cleanup.ts`).
  The run in progress, and a run that begins within 60 s of the fence, leave
  a fenced record as it is (record and projections; the page and its members
  still count), and a membership listing does not delete it, until a run
  that began after the fence completes (applies its `end`); the run after
  that reads after the edit and writes it. A run that begins later is not
  held: its pages may carry a newer change from another device, and the
  fence only covers read-ahead and replica lag. The bound stays well under
  the 10-minute `CATCH_UP_OVERLAP`, so the catch-up after a held run reaches
  back past the edit and brings anything the held run skipped. Fences are
  timed on the engine's wall clock. Edits are
  fenced from the first run of the session on, also between runs (the pauses
  between second-pass streams); with the streamed sync off nothing is kept.
  This mirrors the exchange, which drops a query response that predates a
  settled mutation (`predatesMutation`).
- Lane state and members live in the cache database (`sync_lanes`,
  `sync_members`, storage schema 14) and are wiped with it, also when a
  schema change drops any type's records. Records deleted from the cache
  (`delete_batch*`) leave the members tables in the same transaction, and a
  permission transition that retires records forgets every lane's state and
  members with it, so records that come back when access returns are fetched
  whole. A lane row the engine cannot decode is treated as absent (logged),
  so it costs that lane a fresh pass instead of failing every run.
- One run at a time per database: the native host and the browser driver
  answer a second start with `busy`; the browser engine replaces a run left
  over from a driver that went away.
- A run stops on the host's `sync.stop` (the worker's `sync-stop`, the native `graphql_cache_sync_stop`), when the browser engine parks or is disposed, or
  when the native app is suspended. Progress up to the last written page is
  kept; the next run resumes from `resume`.
- The host's `sync.lanes` (the worker's `sync-lanes`, the native
  `graphql_cache_sync_lanes`) returns every lane's saved state
  (`Engine::sync_lane_states`, the same read `sync_begin` builds the request
  from) for the debug view. It only reads and never touches the run: the
  browser worker queues it at the run's own hydration priority, so it runs
  between frames and behind foreground requests; the native plugin takes the
  engine as a read, without a turn, so it waits for at most the frame being
  applied and the next frame waits for at most this read.
- A failed lane fails alone. The server sends `laneError` instead of a page
  it could not run or read. A page the cache cannot write (GraphQL errors, no
  data, `data.user.id` or paging fields, an item without an id, a bad
  watermark, a normalize error) writes nothing and refuses its lane, whose later frames are skipped.
  Either way the lane keeps the saved state of its last written page while
  the other lanes carry on, and the run result reports it as the lane
  summary's `error`. A frame for a lane after its `laneError`, a second
  `laneError`, or `end: error` breaks the stream and fails the run.
- A failed run says why: `SyncStreamError` is `Decode`, `Truncated` (the body
  ended without `end`), `ServerEnd` (`end: error`), `Plan`, `State` or
  `Superseded`, and the hosts pass the first three as the stream failure's
  `class` (`decode`, `truncated`, `server_end`; a transport failure is
  `network`). A run the server ended at its deadline reports `deadline`.
- The native run is traced as `graphql_cache.sync_run` (local logs only; the
  native app exports no spans), parented by the start command's
  `traceparent`, with its outcome (`complete`, `maxPages`, `deadline`,
  `stopped`, `failed`), failure kind and class, HTTP status and counts. A
  panic in the run frees its slot and reports `write`.

## Minimal fields

The first pass selects minimal rows: what a row renders plus every field lists
filter, sort or group by. Rows must stay complete for the local filter index
(`crates/local_cache/soup_filter_cache_adapter`): a document-kind record is indexed only
when it has `cacheProjection`, `ownerId`, `fileType`, `projectId`,
`createdAt`, `updatedAt`, `subType`, `properties`, `notifications` and
`isFavorited`. Without one of them, rows are written but silently stay out of
local filtering; `soup_filter_cache_adapter/src/test/sync_minimal_fields.rs`
pins the selection, and `soup_sync_stream`'s catalog test checks the lanes
select it. The minimal lanes (`tasks`, `documents-recent`, `documents-rest`)
share one operation, `SoupBackfillSyncMinimalRows`, and the five ID listings
share `SoupSyncIds`. The selections are the app's: these operations live in
`apps/web/src/lib/service-clients/service-storage/graphql/sync-lanes.graphql`
and select their fields inline, so a field the app starts filtering on needs
adding there; the other lanes run the app's own backfill operations and
fragments. The server's catalog tests plan and validate every lane with the
documents the app sends, from a fixture its
`src/lib/queries/soup/sync/lane-queries.test.ts` writes
(`crates/graphql/soup_sync_stream/src/catalog/test/client_queries.json`). A
channel row carries what the channel list renders plus what the filter index
needs. Property definitions are not sent with
every item.

## Load order

The server's catalog (`crates/graphql/soup_sync_stream/src/catalog.rs`) holds each
pass's lanes in this order; the app runs the passes and paces their streams.

A pass's lanes write in order within its stream, so the order decides what
the app holds first. The first pass runs the small lanes the whole app
reads, then the inbox, the calendar and recent documents, and every task
last; the second pass starts with the rest of the core entities and
documents.

First pass (one stream, no `maxPages`): `channels`, `task-projects`,
`email-shared`, `email-recent` (60 days, no bodies), `calendar-near-*`
(2 months each way), `documents-recent` (1,000 most recently viewed or
updated), `tasks` (every task, minimal rows), then the membership lanes
`tasks-ids`, `task-projects-ids`, `channels-ids`, `documents-ids`,
`crm-companies-ids`, `crm-contacts-ids` and `email-shared-ids`, which list
complete scopes. CRM listings sort by a record's first interaction, which only
moves earlier, so a newest-first scan misses no record either.

Second pass (repeated streams, each resuming from saved state, 2 s apart):
`core-rest`, `crm-companies` (the current team's visible companies),
`documents-rest`, `calendar-far-*` (12 months each way),
`email-older` (back to 1 year, at most 10,000 threads), `crm-contacts`, then
full details for tasks and documents and email message pages
(`email-content`). The first stream asks for 20 pages; each later one for as
many as the previous stream's rate says fit 15 s and 32 MiB (10 to 2,000
pages), and a stream still running after 30 s is stopped, keeping its written
pages, from which the next is sized (`SECOND_PASS_STREAM` and
`nextSecondPassStream` in `apps/web/src/lib/queries/soup/sync/policy.ts`).
The 30 s box bounds how long a stream's writes compete with the app, not
server waits: after a stream it stopped before its first page (a wait for a
turn, a slow statement), the next asks for as many pages and is not stopped.
A calendar window is fetched whole each stream, so after a stream that ended
inside one having completed no lane, the next asks for at least twice the
pages and is not stopped. Three streams in a row that end early without
writing a page stop the pass (`no_pages`), which waits and resumes like a
stream out of retries (see [App](#app)).

A completed lane runs again on later passes with "changed since its
watermark", less a 10-minute overlap; membership lanes, channels and shared email run in full every
time. Channel messages and threads, and calls, are not synced. Contacts are
not a lane: the app's contact directory backfill (`queries/contacts`) keeps
them, beside the sync.

The `channels` lane selects every field the channel directory reads
(`ChannelDirectoryFields`), since a record missing one is left out of it. The
directory (`queries/channel/directory.ts`) reads only the paged channel
lane's checkpoint, whichever way the cache was filled: the leader keeps it
from the stream (`sync/channel-checkpoint.ts`). While the first pass runs
and `channels` is not done, it touches the checkpoint when each stream starts
and every 10 s, through busy waits, retry backoff and lane pauses too, so
other tabs see progress and the directory's 30 s stall rule does not fire;
touching ends when the sync stops to wait for a resume or falls back to
paging. When a stream result reports `channels` done (a failed stream's
partial result included), or a first-pass stream succeeds without `channels`
though it did not skip it (the server leaves out a lane done since the pass
began, so the result that reported it done was lost), it completes the
checkpoint with the pass's client start time, if the storage generation is
still the one the stream began against; after three failures of the lane in a
pass it marks it failed. Without progress for 30 s the directory pages the
network itself, as for a stalled paged lane.

## App

`useSoupBackfills` (`apps/web/src/lib/queries/soup/backfill.ts`) starts
nothing until the remote flag `enable-streamed-cache-sync` has loaded, and,
when it is on, the calendar flag too (either can be set locally, and a local
value never loads). Then the leader tab runs the streamed sync
(`sync/stream.ts`) when the flag is on and the cache host can stream
(`CacheHost.sync`), and the paged backfill as before otherwise (a paged run
first stops any native run a reloaded webview left, waiting up to 5 s for it
to finish its page). The calendar flag is read when the sync starts; a change
restarts a streaming sync. The streamed sync gives way to the paged backfill for the
rest of that sync (`SyncFallback`, `fallbackFor` in `sync/stream.ts`) when:

- the host cannot stream (`host_unsupported`: a native build older than the
  sync commands answers `Command … not found`, a retired host);
- the server refuses the stream (`server_refused`: any 4xx but 401, 408, 409
  and 429: 403 from the kill switch, 426 for the cache engine's protocol, 404,
  405 or 410 without the endpoint, 400 for the request, and whatever a proxy
  refuses);
- the sync stopped three times in a row (`repeated_stops`), whatever the
  failure, a 5xx included;
- the server has been busy (409, 429, 503) for more than 5 minutes, or its
  `Retry-After` would carry the wait past that (`busy_too_long`);
- the app's own sync code failed (`defect`, logged through `Telemetry.error`).

The next sync trigger (a reload, a flag, user or leader change) tries the
stream again.

A lane that fails is re-run in the same pass after 2 s, then 4 s; after three
failures it is left out of the pass and resumes on the next one. A first-pass
stream the server ended early (`deadline`) is resumed until the pass
completes, and only then does the second pass start. A stream that fails is
retried five times with backoff; a busy server is instead asked again after
its `Retry-After` (30 s when it gives none) without spending those retries. A
`busy` answer from the cache engine (a run is still open on it) stops that run
and asks again, up to three times per stream, without spending a retry. A 401
refreshes the session (the shared `fetchToken`; the native opener shares the
webview's cookie jar) before the retry.

A sync whose stream used up its retries stops and waits
(`sync/resume.ts`), then runs again from the state saved in the cache: when
the device comes back online, when the app returns to the foreground, or
after a pause of 1 minute, doubled per stop in a row up to 5 minutes and
spread by a fifth either way; a pause that runs out while the tab is hidden
waits for the foreground or the network. The pause covers a server that was
unreachable while the device stayed online, which raises no event. A resumed
sync skips a pass it already completed, so a stop in the second pass resumes
the second pass, and it keeps the stopped pass's start and its lanes' failure
counts. A pass whose streams end early without writing a page three times in
a row stops the same way (`no_pages`). The stop count resets once a stream
completes or writes a page (a failed or stopped stream's partial result
included). This holds for every failure, a run its host stopped included
(`aborted`: a parked browser engine, a suspended native app), until the
fallback rules above send the sync to paging.

A run is never left without an owner: a tab that leaves with a `sync-start`
in flight has the coordinator send a `sync-stop` naming that run (the engine
ignores it when another run holds the engine, such as the next leader's
that arrived first), a start that a stop
overtook while it waited for admission (the browser worker) or for the
native cache to open (the native host) is never sent, and the native host
stops its run when the start call itself fails. A native stop that returns
while a start sent before it is still unsettled is sent once more, since the
plugin may have received the start after the stop.

### Telemetry

`apps/web/src/lib/queries/soup/sync/telemetry.ts` traces the sync.

- Each pass is a `graphql_cache.sync.pass` span opened when the pass starts,
  with its streams as children: `cache.sync_mode=streamed`, outcome
  (`complete`, `interrupted` when the app stopped it, `aborted` when the host
  did, `no_pages` when its streams kept ending without a page, `defect` when
  the app's own sync code failed, `fallback` with
  `cache.sync_fallback_reason` and, for `server_refused`,
  `cache.sync_refused_status`, or the failure it gave up on: `stalled` for a
  connection that went silent). Only `http`, `stream`, `stalled`, `write` and
  `defect` are errors. A run that follows a stop carries
  `cache.sync_resumes` and `cache.sync_resumed_by` (`online`, `foreground` or
  `timer`). It carries the pass's streams, busy answers (409, 429, 503, and
  the engine's `busy`), stopped and failed streams, bytes, pages, items, write
  time and failed lanes.
- Each stream the app opens is a `graphql_cache.sync.stream` client span:
  pass, stream index within the sync (`cache.sync_stream`), outcome
  (`complete`, `maxPages`, `deadline`, or the failure kind, with
  `http.response.status_code` for an HTTP failure), `cache.sync_stop`
  (`timebox` for the second pass's 30 s limit, `interrupt`, `host`),
  `cache.sync_failure_class` (`network`, `decode`, `truncated`, `server_end`
  from the host, `app` for an exception in the app), `cache.sync_refetch`,
  `cache.sync_failed_lane_ids` (at most 32 catalog ids), duration, bytes,
  lanes, pages, items and cache write time. Its trace context travels in the
  run's request headers, on the browser worker and the native plugin alike,
  so one trace runs from the app's stream to the server's `soup.sync_stream`
  and each page's `graphql.execute`; the request's `client` block carries the
  session and stream index for the server's span.
- `cache.sync_session` is the same on every span of one sync, across its
  stops, and links its passes and streams.
- The paged backfill records `cache.sync_mode` (`paged` or `paged_fallback`)
  and `cache.sync_fallback_reason` (`flag_off` or a fallback reason) on each
  `graphql_cache.backfill` span, and one `graphql_cache.backfill.run` span per
  paged run (outcome, duration, pages, lanes), so flag-on and flag-off syncs
  compare by `cache.sync_mode`.
- Two warnings are exported through `Telemetry.warn`: a lane that failed
  (`cache.sync_lane`, `cache.sync_lane_failures`) and a sync that stopped
  after its retries (`cache.sync_session`, `cache.sync_outcome`,
  `cache.sync_stops`).
- `sync-start` and `sync-stop` are counted in the cache telemetry's own
  `sync` category, not as writes, and the native IPC span for a sync start
  carries no sampling class.
- Attributes are counts, durations and fixed classes; lane errors and failure
  messages are not recorded.
- A failure to record never fails the sync: the stream runs untraced.

### Debug view

Settings → Debug (staff only) shows the sync
(`features/settings/components/cache-sync-debug.tsx`):

- Every lane of each pass from the start, in load order, from one client list
  (`SYNC_LANE_ORDER` in `sync/lane-order.ts`, mirrored from the catalog;
  `lane-order.test.ts` fails when it differs from the catalog's
  `expected_lanes.json`, so a reorder edits the catalog, the fixture and that
  list). A pass's calendar windows (`calendar-near-*`, `calendar-far-*`) are
  one row counting the windows done; window ids are numbered per stream, so
  the row counts windows, not months, and the row cannot tell how many
  windows remain: it is in progress once a window ran in the pass, and done
  only once the pass completed. "N of M lanes done" counts that list (the
  calendar row only while calendars sync).
- Each lane's status comes from its saved state (`sync/lane-status.ts`),
  which the open view reads through the host's `sync.lanes` about once a
  second, skipping ticks while the tab is hidden: in progress (`resume`, or
  pages of a pass other than its last completed one, with the pages and
  items written so far), done this pass (`completedAt` at or after the
  pass's start), done earlier, or not started. "This pass" is the pass's
  start its streams send as `completedSince`: the current session's, once
  it began the pass, else the latest stored session that began it, so a
  reloaded page measures from the session before the reload until its own
  sync starts the pass again (lanes done before then show as done earlier,
  since the new pass catches them up). The run loop's events add failures,
  skipped lanes, errors and write time. A native build without
  `graphql_cache_sync_lanes` says it cannot report lane state, and the rows
  fall back to what this tab's streams reported.
- The leader tab's session: streamed or paged and why, the stream or wait in
  progress, resumes, the session id, and when all data synced.
  `sync/sync-debug.ts` folds events the run loop and `runCacheSync` record.
- Each run of the sync is a session (`S<n>`), numbered per user across
  reloads. Its summary and the last 50 streams, each labelled by its
  session, are kept in `localStorage` (`sync/sync-debug-history.ts`, the last
  20 sessions) for the signed-in user, removed on sign-out and replaced when
  another user's sync records; a tab that does not run the sync (or
  stopped it when another tab took the lead) reads them each second. Only
  the tab whose session is the latest stored one writes (each session names
  its tab), so a tab that lost the lead never overwrites the new leader's,
  and a run's events carry a key unique in its tab, so a run that settles
  after a user switch changes nothing. Nothing is recorded without the
  login marker, which a sign-out clears before it clears the history, so
  a sync the sign-out's cache wipe restarts stores nothing. Storage failures
  only lose the history.
