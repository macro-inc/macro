# Web routes

Top-level route table (`routes.ts`) and agent navigation exposure.

## Gotchas

- **Agent route allowlist:** Routes are closed to `macro.ui.open` unless marked
  `info: OPEN_TO_AGENTS` in `routes.ts`. After changing `OPEN_TO_AGENTS`, update
  the server table with
  `UPDATE_AGENT_ROUTE_TABLE=1 bun run test -- src/features/agent-navigation`
  (from `apps/web`).

## Checks

- `bun run test src/routes src/features/agent-navigation` (from `apps/web`)
