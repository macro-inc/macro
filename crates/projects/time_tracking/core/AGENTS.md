# time_tracking_core

The domain: models, ports and services. No I/O. Family guide: [`time_tracking`](../AGENTS.md).

## Map

- `activity`: What counts as activity in time tracking: logging time on a task, recorded on the task with the person who log…
- `events`: Time entry facts published to `macro.time_entries` after each write commits.
- `models`: Time entries, the running timer, and the rules both follow.
- `planned`: Planned sessions: a person's plan to work on a task from one instant to another, and the rules plans follow.
- `ports`: Ports (trait contracts) for the time tracking domain.
- `report`: Reports over logged time: totals for a period, grouped by person, task or day, and the entries behind them as…
- `report_service`: Reports over logged time: who sees which totals, and how each scope is bounded before its entries are read.
- `service`: The time tracking service: who may log, see, change and delete time on a task, and how a person's one timer st…
