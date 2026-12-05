# calendar_events_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`calendar_events`](../AGENTS.md).

## Map

- `calendar_service_mutations`: Calendar-service HTTP adapter for the mutation port.
- `gateway_refresh`: Connection-gateway adapter for the calendar refresh ports.
- `google`: Google Calendar API adapter.
- `notification_notifier`: Notification-service calendar reminder notifier.
- `pg`: PostgreSQL calendar repository.
- `pg_team`: PostgreSQL facts for team-calendar sharing.
- `sqs_dispatch_queue`: SQS calendar reminder dispatch queue.
