# notification_service

## What it is

Notifications' deployable service: it composes the `notification` domain crate
into a process with an HTTP API (listing, reading, muting, settings, pings) and
the Kafka-driven egress worker that sends email, mobile push and websocket
notifications.

## Start here

- `src/main.rs`, `src/wiring.rs`: the composition root and adapters from
  `crates/notification`.
- `src/api.rs`: HTTP routes (`user_notification.rs`, `unsubscribe.rs`,
  `notification_settings.rs`, `ping.rs`).
- `src/ping.rs`, `src/ping/outbound/`: pings (`POST /user_notifications/send`),
  their feed check, allowance and flag.
- `src/model/notification.rs`: service-local request and response shapes.
- `README.md`: local database setup.

## Scope

- Owns: process wiring, HTTP routes and pings.
- Not here: digesting, egress rules and send decisions → `crates/notification`
  and `crates/notification_db_client`.

## Recipes

- Add a route: a module under `src/api/` → `src/api.rs` → `src/api/swagger.rs`.
- Add an egress channel: the port in `crates/notification` → wire the adapter
  in `src/main.rs`.
- Add a notification kind: [guide](../../docs/guides/add-notification-kind.md).

## Checks

- `cargo test -p notification_service` (needs local MacroDB: `just run_dbs -d`,
  then `sqlx database setup` from `crates/notification_db_client`).

## Gotchas

- Pings live here, not in `crates/notification`, because `model_notifications`
  depends on that crate.
- A ping checks the sender can see the link, then per recipient that they can
  see it, that their inbox would list it (`FeedVisibility`) and the hourly
  caps (`src/ping/outbound/allowance.rs`); failures are skipped and reported.
  Ids derive from sender, entity, recipients, text and a ten-minute window,
  so the ingress drops repeats.
- The feed check reads the primary database (a replica misses fresh shares)
  and needs the real CRM service (the no-op lists no companies or contacts).
- Recipients are checked 8 at a time per send and 16 per process so large
  sends queue instead of draining the primary pool;
  `benchmark_recipient_checks` reprints the per-recipient cost.
- A kind that becomes linkable needs entities in `fixtures/ping_links.sql`
  or `src/ping/test/delivered.rs` fails (`NOT_IN_FIXTURE` lists exceptions).
- Pings are flag-gated per sender (`enable-agent-notifications`, read first):
  without `POSTHOG_API_KEY` they are off (403), and an unreadable flag is 503,
  never a send. Local stacks have them on.
- Never put notification payloads on spans; record ids and types.
- Set `SES_CONFIGURATION_SET` only once the configuration set exists and the
  stack's SES policy is deployed.
- Keep frontend push validators generated from the OpenAPI components of
  `notification::domain::models::apple`.
- The retention Lambda is a separate binary and role:
  `services/notification_retention_service`.

## Related

- Runbooks: [retention](../../docs/runbooks/notification-retention.md),
  [state migration](../../docs/runbooks/notification-state-migration.md)
- `crates/notification/AGENTS.md`; skill: `new-service`
