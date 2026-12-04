# scheduled_action_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`scheduled_action`](../AGENTS.md).

## Map

- `axum_router`
- `draft_job_router`: Background routine drafts over HTTP: start one, list and read them, and cancel or discard one.
- `draft_router`
- `event_run_worker`: Bounded continuous event dispatch.
- `kafka_consumer`: Durable event intake, independent of routine execution.
- `suggestion_router`
- `task_dates`: Routines' "Task is due" and "Task starts" triggers: each task date the timer fires enters event admission as a…
- `template_router`
- `swagger`
