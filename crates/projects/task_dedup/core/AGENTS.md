# task_dedup_core

The domain: models, ports and services. No I/O. Family guide: [`task_dedup`](../AGENTS.md).

## Map

- `eval`: The labeled corpus schema the semantic evaluation of duplicate detection runs against.
- `models`: Domain models for task duplicate detection.
- `ports`: Ports for the task duplicate detection pipeline.
- `service`: Domain service for task duplicate detection.

## Boundaries

The document router uses `service::TaskDuplicateDetection` to call the domain
service. The document storage service supplies the concrete adapters.
