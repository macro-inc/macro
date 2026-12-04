# stripe_inbox_core

The domain: models, ports and services. No I/O. Family guide: [`stripe_inbox`](../AGENTS.md).

## Map

- `audit`: The daily detect-only audit: finds webhooks we never received, types we receive but nobody applies, snapshots…
- `customers`: Stripe customers as the inbox holds them: from `customer.*` events, or read from Stripe once when a consumer n…
- `model`: What the inbox stores, orders by, and hands to consumers.
- `ports`: What the inbox needs from storage, from Stripe, and from its consumers.
- `service`: Receives verified events and applies them, per consumer and customer, in order.
- `translate`: The only code that reads Stripe JSON.
- `telemetry`: W3C trace context carried on stored events, so processing joins the webhook's trace.

## Boundaries

  types it is generic over (`P: StripeTypes`). Tests use the SDK binding
  `stripe_sdk_types::StripeSdk` as a dev-dependency.
