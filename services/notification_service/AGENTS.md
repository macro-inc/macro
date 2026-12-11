# notification_service

Notifications' deployable service: composes the `notification` domain crate into a process
with an HTTP API (listing, reading, muting, settings, pings) and the Kafka-driven egress
worker that sends email, mobile push and websocket notifications. Digesting, egress rules
and send decisions belong to `crates/notifications/notification` and `crates/notifications/notification_db_client`;
the retention Lambda is `services/notification_retention_service`. Runbooks:
[retention](../../docs/runbooks/notification-retention.md),
[state migration](../../docs/runbooks/notification-state-migration.md).

## Recipes

- Add a route: a module under `src/api/` → `src/api.rs` → `src/api/swagger.rs`.
- Add a notification kind: [guide](../../docs/guides/add-notification-kind.md).

## Checks

- `cargo test -p notification_service` (needs a local MacroDB: `just run_dbs -d`, then
  `sqlx database setup` from `crates/notifications/notification_db_client`).

## Gotchas

- Pings (`src/ping.rs`, `POST /user_notifications/send`) live here, not in
  `crates/notifications/notification`, because `model_notifications` depends on that crate.
- A ping checks the sender can see the link, then per recipient that they can see it, that
  their inbox would list it (`FeedVisibility`) and the hourly caps
  (`src/ping/outbound/allowance.rs`); failures are skipped and reported. Ids derive from
  sender, entity, recipients, text and a ten-minute window, so the ingress drops repeats.
- The feed check reads the primary database (a replica misses fresh shares) and needs the
  real CRM service (the no-op lists no companies or contacts).
- Recipients are checked 8 at a time per send and 16 per process so large sends queue
  instead of draining the primary pool; `benchmark_recipient_checks` reprints the
  per-recipient cost.
- A kind that becomes linkable needs entities in `fixtures/ping_links.sql` or
  `src/ping/test/delivered.rs` fails (`NOT_IN_FIXTURE` lists exceptions).
- Pings are flag-gated per sender (`enable-agent-notifications`, read first; the
  service requires `POSTHOG_API_KEY`): off is 403, and an unreadable flag is 503, never a
  send. Local stacks read it from flagPig.
- Never put notification payloads on spans; record ids and types.
- Set `SES_CONFIGURATION_SET` (prd Doppler: `notification-email-prod`) only once the
  notification-service stack that creates the set and its SES policy is deployed.
- Keep frontend push validators generated from the OpenAPI components of
  `notification_core::models::apple`.
