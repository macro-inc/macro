# calendar_scheduling_core

The domain: models, ports and services. No I/O. Family guide: [`calendar_scheduling`](../AGENTS.md).

## Map

- `availability`: Deterministic, timezone-aware slot generation and configuration validation.
- `models`: Scheduling value objects and persisted booking records.
- `ports`: Persistence and calendar capabilities required by scheduling policy.
- `service`: Scheduling use cases, authorization, and booking state transitions.
- `booking_link_models`: Complete booking-link drafts, independent of transport and persisted identities.
- `booking_links`: Single-link workflows.
- `insights`: Calendar-local booking statistics with the same definitions as the settings UI.
- `management`: Booking management workflows shared by interactive and headless clients.
- `administration`: Authorized scheduling operations exposed to administration clients.
