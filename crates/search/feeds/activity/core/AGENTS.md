# activity_core

The domain: models, ports and services. No I/O. Family guide: [`activity`](../AGENTS.md).

## Map

- `activity_range`: The subject's own activity in a time range, newest first and capped, with property changes resolved for the su…
- `events`: Broker event models for realtime activity delivery.
- `models`: The activity model — the protocol domains implement and the storage shape the consumer persists.
- `overview`: A subject's activity summarized over a bounded window of local dates.
- `ports`: Storage ports for activities.
- `realtime`: Realtime distribution of recorded activities to user-scoped subscribers.
- `service`: Activity read use cases.
- `timeline`: Bounded activity reads for chronological timelines owned by other domains.
- `visible_reads`: Current project and CRM visibility for personal activity surfaces.
- `announcements`: Recipient policy and bounded best-effort activity delivery.
- `materializer`: Durable activity ingestion followed by best-effort realtime announcement.

## Boundaries

Current project/CRM visibility, raw cursor handling, activity policy and realtime
orchestration stay here behind ports. Broker event contracts come from
`macro_event_broker_core`; consumer features must not activate its transport
in core.

CRM entity previews combine `crm_history_sources` under their current parent
before applying the per-entity limit and property-definition visibility.

## Checks

- `just rust-test -p activity_core --all-features`.
