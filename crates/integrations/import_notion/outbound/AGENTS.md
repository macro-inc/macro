# import_notion_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`import_notion`](../AGENTS.md).

## Map

- `connected`: Reaching a user's Notion through their Notion connection: the connectors services decide which connection coun…
- `rest`: A `NotionApi` over Notion's REST API: request shapes, decoding, pacing and retries, independent of how reque…

## Activation and fixtures

- Keep normal `connectors` and its API re-exports: its legacy provider/default
  request must remain outside the pure core. Do not replace it with a core-only
  dependency without explicitly qualifying the activation change.
- Provider wire fixtures live in `outbound/fixtures`; tests retain every payload.
