---
name: pattern-webhooks
description: "How webhooks are received and sent here — an inbound vendor webhook verifies its signature on the raw body, stores the event durably, answers 2xx, and a leased worker applies it idempotently in order; outbound Macro webhooks go only through the webhook crate (Kafka ingestion, FIFO SQS, signed tracked delivery). Load before adding or changing an endpoint a third party POSTs to, a webhook secret or signature check, a secret-URL endpoint, or anything that sends Macro events to a customer's URL."
---

# Webhooks pattern

**Inbound.** A vendor webhook is untrusted, retried, out of order and
duplicated. The handler does four things and nothing else:
1. verify the signature over the raw bytes;
2. store the event, deduplicated on the vendor's event id;
3. wake the worker;
4. answer 2xx.

A leased worker applies stored events through the domain, in order per
ordering key, idempotently, with backoff and a dead state you can replay. The
handler never calls the vendor and never does domain work, so a slow or
failing domain never makes the vendor redeliver or give up.

**Outbound.** Customers subscribe to Macro events through `crates/integrations/webhook`:
Kafka ingestion → FIFO SQS per webhook → a signed, tracked HTTP delivery with
retries ([its README](../../../crates/integrations/webhook/README.md) is the contract).
Never send Macro events to a user URL from anywhere else.

## Role model

`crates/billing/stripe_inbox` with its handler,
`services/authentication_service/src/api/webhooks/user/stripe_webhook.rs`. It
is the model because it is the only inbound webhook that does all of it:
- verify, then `INSERT … ON CONFLICT DO NOTHING`, `NOTIFY`, 200;
- a pure translator that is the only reader of vendor JSON, covering every
  API version, with fixtures;
- per-consumer, per-customer cursors leased with `SKIP LOCKED`, so one
  failure holds back nothing else;
- `Retry` versus `Reject`, dead-lettering, replay routes and a daily audit.

Read [the design](../../../docs/architecture/stripe-event-inbox.md) before
copying it. Not built: a shared inbox crate. Until there is one, copy this
shape into the owning domain ([pattern-background-jobs](../pattern-background-jobs/SKILL.md)).

Second example, for a per-user webhook a sync registers: `granola_sync`
(encrypted per-webhook signing secrets, deliveries stored then leased).

Anti-examples:
- `github` (`github_sync_router.rs` → `process_webhook_event`) and `cal`
  verify with hand-rolled HMAC in the domain service and do the domain work
  inside the request. A slow apply times out the delivery, and a crash loses
  the event.
- The HMAC-SHA256 check is copied in several crates. Use the vendor's SDK
  verifier (Stripe's `construct_event`) or one constant-time `verify_slice`
  in an inbound extractor, never `==` on hex strings.

## How we do it

- **Route.** Mount the route outside user authentication, in the owning
  crate's `inbound/` ([pattern-http](../pattern-http/SKILL.md)). Take
  `axum::body::Bytes`: verify the exact bytes before parsing. Copy `github`'s
  `GithubWebhookEventExtractor` shape for a verifying extractor, not its
  handler.
- **Secrets.** Webhook secrets come from config, per environment
  ([pattern-config](../pattern-config/SKILL.md)). Per-user secrets are stored
  encrypted (CS-72, [pattern-encrypted-db](../pattern-encrypted-db/SKILL.md)).
  An empty secret never verifies (`webhook_signature::verify` fails closed).
- **Secret-URL endpoints** (no vendor signature: `database_webhooks`,
  Pipedream's `?secret=`): a random token in the path, stored only as a
  SHA-256 with a display prefix (`database_webhooks/core/src/token.rs`),
  shown once, revocable, and never mintable by an agent's program.
- **Status codes.** 2xx once stored. 5xx when storage failed, so the vendor
  retries. 400 for a bad signature or body. Some vendors discard a delivery
  for good on any 4xx (Granola), so answer 503 while setup is in flight.
- **Apply.** Idempotent per event id. Order by the vendor's creation time per
  ordering key, and handle late events. Outbound writes to the vendor carry
  an idempotency key derived from consumer + event id + action.
- **Outbound.** A new Macro event for customers is a match rule in
  `webhook/core/src/ingestion.rs` plus its consumers. A new agent-trigger
  shape needs an arm there, or the SSE fan-out drops it silently. Delivery
  signing is `webhook_signature` (`x-macro-signature`), shared with the SDK's
  `packages/sdk/src/events/verify.ts`. Change both together.

## Rules

- [Observability](../../rules/observability.md): vendors send no
  `traceparent`. Record the vendor's delivery and event ids as span fields,
  link the apply span to the receive, and never log payloads, signatures or
  secrets.
- CS-72 in [`rust/security.md`](../../rules/rust/security.md) for stored
  secrets; CS-61 and CS-66 in [`rust/libraries.md`](../../rules/rust/libraries.md)
  for the worker loop.
- `webhook`'s `core/src/blocked_address.rs` is the one classifier for outbound
  URLs. Never add a second check.

## Gotchas

- Vendors don't deliver in order. An event older than the cursor must rewind
  it or be provably irrelevant (stripe's rewind rule).
- Parsing JSON before verifying, or re-serializing it, breaks the signature.
- A local stack can't receive vendor webhooks without a public tunnel. Replay
  stored fixtures through the handler instead.
- Outbound webhook signing secrets are stored in plaintext today
  (`webhook` README, Temporary limitations). Don't copy that for new secrets.

## Test

Signature: a valid, a tampered and an empty-secret case against the
extractor. Translator: one vendor fixture per event type and API version.
Worker: duplicate, out-of-order and failing-consumer cases on a migrated
MacroDB (`cargo test -p 'stripe_inbox_*'`, `SQLX_OFFLINE` unset;
[pattern-testing](../pattern-testing/SKILL.md)). Outbound:
`cargo test -p 'webhook_*'`, then a delivery to a local receiver with the
signature checked by the SDK verifier.
