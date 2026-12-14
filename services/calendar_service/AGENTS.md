# calendar_service

Google and Outlook calendar sync, mutations and scheduling behind the gateway's
`/calendar` prefix. Domain logic and adapters live in
[`calendar_events`](../../crates/calendar/calendar_events/AGENTS.md) (which has the sync
round's rules) and `crates/calendar/calendar_scheduling`. Without a Google account, use
[`gmail_emulator`](../../crates/testing/gmail_emulator/AGENTS.md).

## Checks

- `just rust-test -p calendar_service`.
- `just run_local`, then `GET /health` (port 8088 on the default instance).

## Gotchas

- Server spans come from `macro_tower_layers` (`api::traced`); tower-http's
  `TraceLayer` span is DEBUG and never exported.
- The router is mounted at both `/` and `/calendar` (`GATEWAY_PATH_PREFIX`):
  the gateway forwards the path unchanged.
- A calendar whose sync fails is isolated: it keeps its error and waits for the
  next push or five-minute poll, whatever `Retry-After` Google sent.
- Reap unclaimed Google jobs one hour after publication. Started jobs and
  expired leases have a 15-minute stall bound. Preserve a deferred round's
  start and cursor across recovery.
- A completed calendar or series resets the stall count. After ten gate
  refusals without progress, badge unfinished calendars and acknowledge the
  failed delivery. Resume after an hour, then daily until the round finishes.
- If the inbox needs reconnect, set `reauth_required` before fetching a token.
- The API and every worker share one tokio runtime on a small task, each round
  in its own root span. On a starvation warning read `cpu_wait_ms` first: near
  `delay_ms`, the task ran out of CPU and `spawn_blocking` won't help.
- The scheduler publishes first and retried imports before routine re-syncs,
  each in `armed_at` order (`created_at` once starved first imports). Keep
  `ROUND_LIMIT` well above what re-syncs arm per interval.
- The Outlook projection relay is the only topic publish and viewer refresh for
  Outlook changes, Macro writes included: it runs while Outlook sync or writes
  are on. `OUTLOOK_SYNC_LOOPS` is a constant, safe at any count.
- One inbox refresh is one gateway request (`GatewayCalendarRefresh`) that also
  reaches teammates; never fan out per teammate. Google syncs nudge viewers only
  on change; sharing changes and uncertain results set `team_ooo_changed`.
- Reauth notifications ride the shared `LinkManagerQueue` consumed by
  `email_service`; don't add a calendar one.
