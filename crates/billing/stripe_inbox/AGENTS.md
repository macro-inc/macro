# stripe_inbox

Role model for `pattern-webhooks`; keep it exemplary, change the skill when you change the shape.

The Stripe event inbox: the webhook stores each verified event; per-consumer cursors
apply them in order per Stripe customer, with retries and dead-lettering; a daily audit
compares Stripe with what Macro holds. Hosted by `services/authentication_service`
(webhook, worker, audit, `POST /internal/stripe_inbox/replay`), which implements
`EventConsumers` in its `outbound/src/stripe_consumers.rs`. Docs:
[design](../../../docs/architecture/stripe-event-inbox.md),
[runbook](../../../docs/runbooks/stripe-event-inbox.md). Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- Add a consumer: `Consumer` + its `event_types` → the `stripe_consumer` enum in a
  migration → the host's `EventConsumers::apply`.
- New endpoint API version: a fixture per event type in `fixtures/` and a translator
  test → `SUPPORTED_API_VERSIONS`. Events in an unsupported version dead-letter.

## Checks

- `cargo test -p stripe_inbox_core -p stripe_inbox_inbound -p stripe_inbox_outbound` (`SQLX_OFFLINE` unset; DB tests need a migrated MacroDB).

## Gotchas

- `core/src/translate.rs` is the only code that reads Stripe JSON: webhook payloads
  (`2019-12-03` on dev, `2025-09-30.clover` on prod) and API reads (`2023-10-16`)
  become the same facts.
- Consumers must be idempotent: a cursor advances after the apply returns, so a crash
  replays the last event, and an event arriving behind a cursor rewinds it so later
  events apply again. Stripe writes use `Idempotency-Key = <consumer>:<event_id>:<action>`.
- `ApplyError::Reject` dead-letters at once, until replayed; `Retry` backs off from 5 s,
  doubling to 1 h, and dead-letters after `MAX_ATTEMPTS` (about 74 hours, past Stripe's
  three days of redelivery). A new event re-arms a cursor whose retries ran out
  (`dead_cause`), never a rejected one.
- A payload cleared by retention is skipped; an event older than `PAYLOAD_RETENTION`
  never rewinds a cursor.
- Same-second events order by event id, which is not Stripe's order; the projection
  keeps the later-received snapshot on a tie.
- Deploy only through `.github/workflows/deploy_all_services.yml`, which migrates
  first; rollback and resend steps are in the runbook.
- Log messages `stripe inbox cursor dead-lettered`, `stripe inbox dead cursors`,
  `stripe inbox backlog` and `stripe audit mismatch` are monitor contracts
  (`infra/stacks/monitoring/monitors/stripe-inbox.ts`).
