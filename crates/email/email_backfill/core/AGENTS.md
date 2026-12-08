# email_backfill_core

The backfill job store port and the lease and completion rules. No I/O. Family guide: [`email_backfill`](../AGENTS.md).

## Map

- `lease`: what a refused lease claim, renewal or completion means for the worker.
- `store`: the `BackfillJobStore` port.
