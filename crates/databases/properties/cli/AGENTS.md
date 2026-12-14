# properties_cli

Operator binaries for the properties family. Family guide: [`properties`](../AGENTS.md).

`status_catalog_switch` copies the seven system Status options into each
personal and team catalog and repoints that catalog's tasks to the copies, or
back with `--undo`. The backend now switches each catalog on its first edit of a
built-in (`properties_outbound::status_catalogs`); the CLI stays for bulk or
manual runs. Operators run it; agents never run it against hosted dev
or prod. Procedure: [runbook](../../../../docs/runbooks/status-catalog-switch.md).

## Gotchas

- Database only: no events. Search catches up through the backfill the runbook names.
- Personal catalog keys are user ids, which hold emails: log team ids only.
- Repoint tasks in small transactions: each holds one of 1024 shared task
  dependency lock keys until commit.
- Copies link to their system option by `source_option_id`, never by name.
- A repoint sets `status_option_group` and `status_source_option_id` from the
  new option in the same `UPDATE`; no trigger maintains them.
- Connection and logging come from [`macro_db_operator`](../../../macro_db/macro_db_operator/AGENTS.md).

## Checks

- `just rust-test -p properties_cli` (local MacroDB).
