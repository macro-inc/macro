# notification_inbox_core

The domain: models, ports and services. No direct adapter I/O. Family guide: [`notification_inbox`](../AGENTS.md).

## Map

- `models`: Notification inbox domain models: rows, entries and scopes.
- `policy`: Membership policy: which groups may appear in the inbox at all.
- `ports`: What the inbox needs beyond the shared feed layer.
- `rows`: Inbox rows: how one group's notifications are cut into rows.
- `service`: The notification inbox use cases: list a page of groups with their rows, recompute known groups, mark rows don…
