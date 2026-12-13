# Status catalog switch

Moves every personal and team catalog from the system Status options to its
own copies of them, or back. A task's catalog comes from
`task_catalog_bindings`; tasks bound to the system catalog stay put.

The backend switches a catalog by itself on its first edit of a built-in status
and moves its tasks with a background job (see the properties README), so this
run is only needed to switch catalogs nobody has edited. An undo moves tasks
back to the built-ins but leaves the copies, and readers show a built-in as its
catalog's copy while one exists, so an undo no longer changes what users see.
A queued `status_catalog_repoints` row also moves the tasks to the copies again.

```sh
cd crates/databases/properties
just status_catalog_switch dev                  # preview (read-only)
just status_catalog_switch dev --apply          # every catalog
just status_catalog_switch dev --apply --undo   # back to the system options
```

Use `prod` in place of `dev` for production.

## Before running

- The statuses migrations have run (seven system Status options with an
  `option_group`; Status SQL functions read option groups). The CLI refuses a
  database without the seven options.
- The backend, web and SDK that read status from its option, including the
  legacy write path, are deployed everywhere.
- `task_catalog_bindings` is backfilled; unbound tasks are not moved.
- Your AWS identity can read the `macro-db-<env>` secret. Unset `DATABASE_URL`,
  `PG*`, `LOCAL_AWS_URL`, `AWS_ENDPOINT_URL*` and `LOG_SENSITIVE_BODIES`.

## What it does

For each catalog, a switch first copies each system option the catalog has no
copy of yet (same name, group, color and order; `source_option_id` set to the
system option). Then it repoints the catalog's tasks from each system option
to its copy, 50 tasks per transaction, 50 ms apart. `--undo` repoints them from
each copy back to its `source_option_id`, so it stays exact after a copy is
renamed; copies stay, and tasks on custom options do not move.

Small transactions matter: each repointed task holds one of the 1024 shared
task dependency lock keys until commit. A catalog-wide transaction made about
40% of unrelated task writes fail in a local test, against about 0.5% now.

Conflicts and lock timeouts retry five times. A catalog that still fails is
counted in `failed_catalogs` and the exit status is 1. Every step is
idempotent: rerun to retry failures, resume an interrupted run, or move tasks
set to a system option after their catalog moved.

Each moved task writes about 1 KB of WAL. Watch replica lag and autovacuum on
`entity_properties`; stop with Ctrl-C if lag grows and rerun later.

The CLI publishes no events. Stdout carries the summary, stderr progress.

## After applying

Reindex task properties in search from the summary's `reindex_updated_after`:
call the indexer's properties backfill with
`{"entity_type": "task", "updated_after": "<reindex_updated_after>"}` and poll
the job until it finishes; see
[Reconciling from the source](search-freshness.md#reconciling-from-the-source).
Open clients show the system option, which has the same name and group, until
they fetch the task again.
