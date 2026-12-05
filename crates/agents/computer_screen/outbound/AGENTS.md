# computer_screen_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`computer_screen`](../AGENTS.md).

## Map

- `lease_changes`: Lease changes from every replica, over one `LISTEN` connection.
- `pg`: `ScreenRepo` over MacroDB's `computer_screen_*` tables.
