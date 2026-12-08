# database_sql_runner_core

The domain: models, ports and services. No I/O. Family guide: [`database_sql_runner`](../AGENTS.md).

## Map

- `view_only` delegates both directions of CRM history identity lookups while
  continuing to cap receipts at view access.

- `view_rows`: Paged view reads: authorize the catalog, compile the existing view model, and keep every cursor bound to the q…
