# stripe_inbox_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`stripe_inbox`](../AGENTS.md).

## Map

- `pg`: The inbox and audit tables in MacroDB.
- `pg_wake`: Wakes the worker when the webhook stores an event (`NOTIFY stripe_inbox`).
- `sdk`: The inbox core bound to the `async-stripe` SDK: every generic type pinned to `StripeSdk`(stripe_sdk_types::S…
- `stripe_api`: The inbox's Stripe reads, as raw JSON (the translator reads every API version), paced so the inbox never takes…
