# calcom_webhooks_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`calcom_webhooks`](../AGENTS.md).

## Map

- `cal_webhook_router`: Cal.com webhook HTTP router.

## Checks

Owns the raw-body limit, signature header extraction and HTTP error mapping. CalApiError wraps the single core CalError; the public handler retains its domain result.
