# reminders_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`reminders`](../AGENTS.md).

## Map

- `notification_notifier`: Notification-service implementation of the `ReminderNotifier` port.
- `pg_reminders_repo`: PostgreSQL storage for email snoozes and delivery claims.
- `sqs_dispatch_queue`: SQS implementation of the `ReminderDispatchQueue` port.
