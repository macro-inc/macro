# calcom_webhooks

## What it is

Part of Calendar: receives cal.com booking-event webhooks and fires
analytics events in response. Macro's own calendar/booking domain lives in
`calendar_events`/`calendar_scheduling`; no other consumers of this crate
in the workspace yet.

## Start here

- `core/src/service.rs` + `core/src/models.rs`: webhook event parsing and policy.
- `inbound/src/cal_webhook_router.rs`: HTTP router validating and dispatching
  cal.com webhook signatures.
- `outbound/src/analytics_client.rs`: analytics sink adapter.

## Scope

- Owns: cal.com webhook signature verification and the booking→analytics-event
  mapping.
- Not here: Macro's own calendar/booking domain → `crates/calendar/calendar_events`,
  `crates/calendar/calendar_scheduling`.

## Boundaries

- Depends on: `analytics_client`, `axum`/`utoipa`/`model_error_response`
 .
- Used by: `services/document_storage_service`, its composition root.

## Recipes

- Handle a new cal.com event type: `core/src/models.rs` (event variant) →
  `core/src/service.rs` → `inbound/src/cal_webhook_router.rs`.

## Checks

- `cargo test -p calcom_webhooks_core`.
- `cargo test -p calcom_webhooks_inbound`.
- `cargo test -p calcom_webhooks_outbound`.
- `cargo test -p calcom_webhooks_core -p calcom_webhooks_inbound -p calcom_webhooks_outbound --all-features`.

## Gotchas

- Webhook signature verification uses HMAC-SHA256 (`hmac`/`sha2`) over the raw
  body; don't re-serialize the payload before verifying.

## Related

- Rules: `.agents/rules/rust/architecture.md`

Inbound wraps HTTP errors locally. Outbound owns the analytics adapter.
