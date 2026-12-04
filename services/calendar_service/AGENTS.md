# calendar_service

## What it is

Calendar feature's deployable service: Google and Outlook calendar sync,
user-initiated calendar mutations and scheduling, behind the gateway's
`/calendar` prefix.

## Start here

- `src/main.rs`: composition root (config, database, Redis, broker, workers,
  router).
- `src/api.rs` + `src/api/context.rs`: the HTTP surface and shared `ApiContext`.
- `src/calendar_backfill.rs` + `src/backfill_queue.rs`: the SQS backfill consumer.
- `src/calendar_outbox.rs`: the sync scheduler and outbox drain.
- `src/calendar_ratelimit.rs`: Macro's per-inbox Google call gate.

## Scope

- Owns: the Google push webhook, mutation routes, sync scheduling and outbox,
  the backfill worker and the Outlook loops.
- Not here: calendar domain logic and the Postgres, Google and Outlook adapters →
  `crates/calendar_events`, `crates/calendar_scheduling`.

## Boundaries

- Depends on: `calendar_events`, `calendar_scheduling`,
  `connection_gateway_client`, `authentication_service_client`,
  `macro_authorization`, `macro_service_urls`.
- Used by: the web app and SDK calendar clients, through the gateway.

## Recipes

- Add a mutation route: `crates/calendar_events` (domain + adapter) →
  `src/api/context.rs` → `src/api.rs` → `src/openapi.rs`.
- Add a backfill step: `src/calendar_backfill.rs` →
  `src/calendar_backfill_adapters.rs` → `src/backfill_queue.rs`.
- Run without a Google account: `crates/gmail_emulator` serves the Calendar API
  and pushes to `/notifications`; its `AGENTS.md` lists the overrides.

## Checks

- `cargo test -p calendar_service` (`SQLX_OFFLINE` unset).
- `just run_local`, then `GET /health` (port 8088 on the default instance).

## Gotchas

- Server spans come from `macro_tower_layers` (`api::traced`); tower-http's
  default `TraceLayer` span is DEBUG, below the exporter's filter, so it sends
  none.
- The router is mounted at both `/` and `/calendar` (`GATEWAY_PATH_PREFIX`)
  because the gateway forwards the path unchanged.
- A calendar whose sync fails is isolated: it keeps its error and waits for the
  next push or five-minute poll, whatever `Retry-After` Google sent.
- Macro's own per-inbox Google gate answers `Deferred` and the backfill delivery
  is hidden for that window (`Disposition::Defer`); it is not a calendar failure.
  `crates/calendar_events/AGENTS.md` has the round's rules.
- The API and every worker share one tokio runtime on a small Fargate task. Each
  worker round runs in its own root span, so match a runtime starvation warning
  to the rounds running then and read its `cpu_wait_ms` first: near `delay_ms`,
  the task ran out of CPU and `spawn_blocking` won't help.
- The scheduler publishes first and retried imports before routine re-syncs,
  each in `armed_at` order; ordering by `created_at` once starved first imports.
  Keep `ROUND_LIMIT` well above what routine re-syncs arm per interval.
- The Outlook projection relay is the only topic publish and viewer refresh for
  an Outlook event's changes, Macro writes included, so it runs while Outlook
  sync or writes are enabled.
- `OUTLOOK_SYNC_LOOPS` is a code constant, safe at any count because one item
  per account runs at a time.
- One inbox refresh is one gateway request (`GatewayCalendarRefresh`) that also
  reaches teammates; never fan out per teammate. A Google sync nudges viewers
  only when it changed something. Sharing changes and uncertain sync results
  set `team_ooo_changed` to `true`.
- Reauth notifications ride the shared `LinkManagerQueue` consumed by
  `email_service`; don't add a calendar-specific one.

## Related

- Rules: `.agents/rules/config-and-service-urls.md`,
  `.agents/rules/observability.md`
- Skill: `new-service`; docs: [new service guide](../../docs/guides/new-service.md)
