# ai_billing_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`ai_billing`](../AGENTS.md).

## Map

- `composition`: How hosts that do not own Stripe compose admission, recording and credit grants.
- `config`: Startup configuration: the mandatory pricing values and the billing switch.
- `entitlement`: Resolves a user's plan and payer from their roles and team membership.
- `http_payment_gateway`: Reads the subscription period through the authentication service, which owns Stripe.
- `http_settlement_trigger`: Asks the authentication service (which owns Stripe) to settle a payer.
- `pg_billing_repo`: Postgres adapter for the billing tables (`ai_billing_account`, `ai_credit_ledger`, `ai_overage_charge`, `ai_cr…
- `pg_credit_grant_repo`: Postgres adapter for operator credit grants on `ai_credit_ledger`.
- `pg_funding_repo`: Durable funding adapter.
- `pg_settlement_candidates`: Finds who the reconciliation sweep should settle, from the usage and billing tables.
- `pg_usage_reader`: Reads AI usage from `ai_usage` at provider cost: counted usage for billing, and every row for showing what an…
- `settling_recorder`: A `UsageRecorder` that books usage and then asks for settlement when the payer has usage past their allowanc…
- `stripe_gateway`: Stripe adapter: one-off Checkout for credit packs, immediate invoices for automatic credit reloads, and the cu…
