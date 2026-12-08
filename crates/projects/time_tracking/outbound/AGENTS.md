# time_tracking_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`time_tracking`](../AGENTS.md).

## Map

- `gateway_updates`: Time tracking changes over the connection gateway: one small message to every open session of the person who m…
- `kafka_events`: Time entry events on Macro's shared event broker.
- `pg_report_repo`: Postgres reads behind reports over logged time.
- `pg_time_repo`: Postgres storage for time entries and timers.
- `project_tasks`: A project's tasks for reports, from the tasks' Project system property.
- `rollout`: Where the time tracking rollout is decided.
