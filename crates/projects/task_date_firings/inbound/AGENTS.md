# task_date_firings_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`task_date_firings`](../AGENTS.md).

## Map

- `kafka_consumer`: Keeps the schedule current from `macro.properties`, under a consumer group of its own: every write to a task's…
- `sweeper`: The sweep's loop: a round, then sleep until the next wake time, a poll interval, or a wake from this process's…
