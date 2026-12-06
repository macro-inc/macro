# calcom_webhooks_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`calcom_webhooks`](../AGENTS.md).

## Map

- `analytics_client`: `AnalyticsSink` adapter over `analytics_client::AnalyticsClient`.

## Checks

Implements AnalyticsSink using the existing analytics client. Event payloads and policy inputs stay unchanged.
