# calendar_scheduling_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`calendar_scheduling`](../AGENTS.md).

## Map

- `macro_services`: Reuses calendar writes, sync projections, and current team membership.
- `meeting_links`: Meeting-link adapter that asks the call service for a Macro call.
- `postgres`: PostgreSQL store with optimistic profile revisions and atomic host reservations.
- `administration_client`: Scheduling administration through the calendar service's authenticated API.
