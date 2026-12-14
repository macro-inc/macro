# soup_sync_stream

The server half of Soup's streamed cache sync: plans a stream's lanes from the
client's saved lane state, runs them page by page, and writes each page as one
NDJSON line. The wire format is the shared contract in
[streamed cache sync](../../../docs/architecture/streamed-cache-sync.md); the cache
decodes it independently, so change both together. Operations:
[runbook](../../../docs/runbooks/streamed-cache-sync.md).

## Checks

- `just rust-test -p soup_sync_stream`; in `apps/web`,
  `bunx vitest run src/lib/queries/soup/sync/lane-queries.test.ts`
  (`UPDATE_SYNC_LANE_QUERIES=1` refreshes its fixture after a lane document
  changes).

## Gotchas

- A new lane operation goes in the app's documents, `LANE_DOCUMENTS` and
  `LANE_QUERIES`; older clients don't send it and lose that lane. Build lane
  filters from `graphql_soup_filter_input` types, never JSON by hand.
- The cache engine sends one protocol number and gets exactly that version. A
  line type an older engine may skip needs no new version; any other wire
  change does, and `PROTOCOL_VERSIONS` covers it on a deployed server before an
  engine sends it. Native apps keep old engines for months.
- Keep a lane's id and its query's operation name: saved state and members key
  on the id, and shipped caches choose page requirements by the name.
- A lane document selects exactly one unaliased Soup or calendar list
  (`LanePlan::new`): stream pages get budgets `/soup/graphql` doesn't.
- `page.resume` is the client's checkpoint, sent back unread; `null` when no
  further page follows in this stream.
- A failing lane sends `laneError` and the next lane runs; `end` is `error` only
  when the stream itself fails.
- `PAGE_TIMEOUT` plus `WAITING_INTERVAL` stays well under the hosts' 90 s stall
  timeout; `STREAM_DEADLINE` ends long connections. A turn is held only while a
  page executes, never while the reader takes the line.
- Span fields are the contract of
  `infra/stacks/monitoring/monitors/soup-sync-stream.ts`; end fields are
  recorded once, in `Drop`. Record counts, bytes, lane ids and server-chosen
  errors only.
- `ndjson_stream` is fused: the gzip layer polls bodies after they end, and a
  bare `unfold` panics there.
- An unknown client time zone plans no calendar windows rather than failing.
