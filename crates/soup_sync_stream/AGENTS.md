# soup_sync_stream

## What it is

The server half of Soup's streamed cache sync: it owns each pass's lanes,
plans a stream's lanes from the client's saved lane state, runs them page by
page and encodes each page as one NDJSON line. The wire format is the shared
contract in
[streamed cache sync](../../docs/architecture/streamed-cache-sync.md); the
cache decodes it independently, so change it only together with that file.

## Start here

- `src/catalog.rs`: each pass's lanes in load order and their operations
  (`LANE_QUERIES`); the lane documents come from the client.
- `src/plan.rs`: lanes from saved state (resume, catch-up, membership);
  `src/calendar.rs` plans calendar windows in the client's time zone.
- `src/runner.rs`: the lane loop, paging, limits and the `soup.sync_stream`
  span.
- `src/frame.rs`, `src/request.rs`: NDJSON frames and request validation.
- `src/turns.rs`: `PageTurns`, page slots shared among open streams.

## Boundaries

- Depends on: `async-graphql` (parser and `Request` only), `chrono-tz`,
  `graphql_soup_filter_input`; no schema or database.
- Used by: `services/document_storage_service/src/api/graphql_soup/stream.rs`,
  which supplies auth, open-stream limits, the budget and the executor.

## Recipes

- Change what a lane selects: edit the app's GraphQL document
  (`apps/web/src/lib/service-clients/service-storage/graphql/sync-lanes.graphql`
  for sync-only operations), then in `apps/web` refresh the fixture with
  `UPDATE_SYNC_LANE_QUERIES=1 bunx vitest run src/lib/queries/soup/sync/lane-queries.test.ts`.
- Add a lane operation: add it to the app's documents and `LANE_DOCUMENTS`
  (`apps/web/src/lib/queries/soup/sync/lane-queries.ts`), then to
  `LANE_QUERIES`. Older clients don't send it and lose that lane.
- Change a lane: `src/catalog.rs`, building filters from
  `graphql_soup_filter_input` types (never JSON by hand), then
  `src/catalog/test/expected_lanes.json`.

## Checks

- `cargo test -p soup_sync_stream`
- `bunx vitest run src/lib/queries/soup/sync/lane-queries.test.ts` in
  `apps/web`.

## Gotchas

- The cache engine sends one protocol number and gets exactly that version.
  A line type an older engine may skip needs no new version; any other wire
  change does, and `PROTOCOL_VERSIONS` covers it on a deployed server before
  an engine sends it. Native apps keep old engines for months.
- Keep a lane's id and its query's operation name: saved state and members
  key on the id, and shipped caches choose page requirements by the name
  (`soup_filter_cache_adapter`'s `sync_lane_requirements` test).
- A lane document selects exactly one unaliased Soup or calendar list
  (`LanePlan::new`): stream pages get budgets `/soup/graphql` doesn't.
- `page.resume` is the client's checkpoint, sent back unread; it is `null`
  when no further page follows in this stream.
- A failing lane sends `laneError` and the next lane runs; `end` is `error`
  only when the stream itself fails.
- `PAGE_TIMEOUT` plus `WAITING_INTERVAL` stays well under the hosts' 90 s
  stall timeout; `STREAM_DEADLINE` ends long connections.
- A turn is held only while a page executes, never while the reader takes the
  line.
- Telemetry records counts, bytes, lane ids and server-chosen errors only.
  Span fields are the contract of
  `infra/stacks/monitoring/monitors/soup-sync-stream.ts`; end fields are
  recorded once, in `Drop`.
- `ndjson_stream` is fused: the gzip layer polls bodies after they end, and a
  bare `unfold` panics there.
- An unknown client time zone plans no calendar windows rather than failing.

## Related

- [Streamed cache sync runbook](../../docs/runbooks/streamed-cache-sync.md)
- Rules: `.agents/rules/observability.md`
