# database_sql_runner_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`database_sql_runner`](../AGENTS.md).

## Map

- `axum_router`: Authenticated SQL execution; visibility and write policy stay in `DatabasesSql`.
- `toolset`: The SQL agent tools (QueryDatabase, SaveDatabaseQuery): they convert the request, run it through [`DatabasesSq…
