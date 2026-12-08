# reminders_core

The domain: models, ports and services. No I/O. Family guide: [`reminders`](../AGENTS.md).

## Map

- `email_collection`: Private reminder metadata for original email rows.
- `models`: Domain models for email reminder delivery.
- `ports`: Ports (trait contracts) for the reminders domain.
- `service`: Email reminder delivery.
- `email_followup`: Durable single-thread email reminder workflow.
