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

## Sync failures

- Clear Outlook transient failures at each committed checkpoint. Three failures
  in a row show a retry badge. Log and refresh both badge transitions.
- Keep HTTP status and bounded Graph code in `calendars.last_sync_http_status`
  and `last_sync_graph_error_code`. Keep provider messages out of stored errors.
- On a bounded view timeout, halve the calendar's page size down to 50 and
  restart the same window with a fresh scan ID. Keep continuations opaque.
  Retire absent events only after the whole window finishes.
