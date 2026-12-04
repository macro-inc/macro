# ai_billing_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`ai_billing`](../AGENTS.md).

## Map

- `admission`: Sanitized HTTP contract for AI admission failures.
- `axum_router`: HTTP API for AI billing: the payer's position, overage settings, credit purchases, the plan catalog, and the i…
- `sweep_worker`: Runs the reconciliation sweep on a schedule, for the service that owns Stripe.
