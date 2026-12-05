# import_core

The domain: models, ports and services. No I/O. Family guide: [`import`](../AGENTS.md).

## Map

- `models`: Pure data model for the import pipeline: sources, statuses, per-source metadata shapes, and foreign-id normali…
- `ports`: Ports (traits) the import domain depends on.
- `service`: The import orchestrator: staging (with team-wide dedup), Slack discovery, and import jobs.
- `toolset`: The AI tools that stage, review and run imports, also driven by the service's own agent sessions.
