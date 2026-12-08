# import_tracker_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`import_tracker`](../AGENTS.md).

## Map

- `connection`: Paced, retried reads through a user's connected app.

## Transport and tests

- Keep normal `connectors` API re-exports and the original provider/default
  request outside the pure core. A port-only retarget is not activation parity.
- Keep `connectors` with `test-fakes` in dev-dependencies as well.
- Shared `test_support.rs` stays at the family root for sibling adapter tests.
