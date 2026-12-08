# ai_usage_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`ai_usage`](../AGENTS.md).

## Map

- `axum_router`: HTTP API for user-scoped AI usage ledger queries (`GET /ai-usage/ledger`) and admin-only cost summaries / model re-pricing (`/ai-cost/*`).
- `models`: HTTP representations of usage and ledger entries.
