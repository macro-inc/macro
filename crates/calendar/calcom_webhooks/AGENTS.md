# calcom_webhooks

## What it is

Part of Calendar: receives cal.com booking-event webhooks and fires
analytics events in response. Macro's own calendar/booking domain lives in
`calendar_events`/`calendar_scheduling`; no other consumers of this crate
in the workspace yet.

## Start here

- `core/src/service.rs` + `core/src/models.rs`: webhook event parsing and policy.
- `inbound/src/cal_webhook_router.rs`: HTTP router validating and dispatching
  cal.com webhook signatures (feature `axum`).
- `outbound/src/analytics_client.rs`: analytics sink adapter (feature `outbound`).

## Scope

- Owns: cal.com webhook signature verification and the booking→analytics-event
  mapping.
- Not here: Macro's own calendar/booking domain → `crates/calendar/calendar_events`,
  `crates/calendar/calendar_scheduling`.

## Boundaries

- Depends on: `analytics_client` (feature `outbound`), `axum`/`utoipa`/`model_error_response`
  (feature `axum`).
- Used by: `services/document_storage_service`, its composition root.

## Recipes

- Handle a new cal.com event type: `core/src/models.rs` (event variant) →
  `core/src/service.rs` → `inbound/src/cal_webhook_router.rs`.

## Checks

- `cargo test -p calcom_webhooks_core`.
- `cargo test -p calcom_webhooks_inbound`.
- `cargo test -p calcom_webhooks_outbound`.
- `cargo test -p calcom_webhooks --all-features`.

## Gotchas

- Webhook signature verification uses HMAC-SHA256 (`hmac`/`sha2`) over the raw
  body; don't re-serialize the payload before verifying.

## Related

- Rules: `.agents/rules/rust/architecture.md`

The facade keeps the original `all`, `axum`, and `outbound` activation and
module paths. Core has no adapter features; HTTP errors are wrapped locally
in inbound, while analytics remains in outbound. Source checkpoints do not
replace the package checks or generated dependency artifacts.
