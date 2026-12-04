# teams_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`teams`](../AGENTS.md).

## Map

- `axum_router`: Axum router for team endpoints.
- `invite_reminder_worker`: Runs the team invite reminder sweep on a schedule.
- `toolset`: Toolset inbound adapter for teams.

## Checks

`TeamHttpError` owns the HTTP projection of core errors. Authorization
extractors, program refusal, status codes and JSON mappings remain here.
Use core contracts directly. HTTP signatures that need concrete Stripe IDs
resolve them through the existing SDK type binding.
