# task_date_firings_core

The domain: models, ports and services. No I/O. Family guide: [`task_date_firings`](../AGENTS.md).

## Map

- `models`: Task dates, the moment each one fires, and the firing handed to handlers.
- `ports`: What the schedule and the sweep need from outside.
- `schedule`: Keeps the schedule current from date changes: a date set or moved is scheduled at its new moment, a cleared on…
- `sweep`: One round of the sweep: claim the rows whose wake time has come, check each against its task as it stands, and…
