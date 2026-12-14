# system_status

Platform status banner. Staff `POST /system-status` (operational, degraded, or major outage
with a message) inserts a `system_status` row, kept as history, then broadcasts the new
`CurrentSystemStatus` as a `system_status` websocket message through the connection
gateway's `/message/broadcast`. Apps load the public `GET /system-status` on start and keep
whichever of the fetched or pushed status is newer (`updatedAt`); the banner remembers a
dismissal by the status's `id`. `services/authentication_service` mounts the router and
lists it in its `src/api/swagger.rs`. Socket delivery: `services/connection_gateway_service`;
banner and dashboard: `apps/web/src/features/system-status/`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p system_status_core -p system_status_inbound -p system_status_outbound --all-features`

## Gotchas

- Only non-operational variants carry a message (`SystemStatus`, and the table's CHECK).
- A failed broadcast does not fail the request: the row is already current, and a retry
  would record a duplicate. Apps refetch on focus.
