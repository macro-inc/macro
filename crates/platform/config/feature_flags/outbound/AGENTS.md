# feature_flags_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`feature_flags`](../AGENTS.md).

## Map

- `posthog`: Strict remote evaluation through PostHog's V2 `/flags` endpoint.
- `posthog_local`: Local evaluation of chosen PostHog flags from their polled definitions.
