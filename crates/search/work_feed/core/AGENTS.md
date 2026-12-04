# work_feed_core

The domain: models, ports and services. No I/O. Family guide: [`work_feed`](../AGENTS.md).

## Map

- `models`: Work feed domain models: Home's items, stacks and scopes.
- `policy`: Membership policy: which entities may appear in the feed at all.
- `service`: The work feed use cases: list a page, recompute known items, mark items done, and undo a done.
- `stacking`: Item scoping and notification stacking.
