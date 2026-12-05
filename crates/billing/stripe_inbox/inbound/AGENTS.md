# stripe_inbox_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`stripe_inbox`](../AGENTS.md).

## Map

- `worker`: Applies due cursors whenever the webhook wakes the worker, and polls as a fallback; runs the audit on an inter…
