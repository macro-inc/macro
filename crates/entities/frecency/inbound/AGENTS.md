# frecency_inbound

Part of frecency scoring: the polling worker that periodically drives `frecency_core`'s event aggregator and persists aggregate scores. Family guide: [`frecency`](../AGENTS.md).

## Map

- `polling_aggregator`: The polling aggregator defines a worker process for updating frecency aggregation records in the background

## Start here

- `src/polling_aggregator.rs`: `FrecencyAggregatorWorkerHandle`.

## Checks

- `just rust-check -p frecency_inbound`
