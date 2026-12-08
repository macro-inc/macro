# ai_usage_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`ai_usage`](../AGENTS.md).

## Map

- `axum_router`: HTTP API for user-scoped AI usage ledger queries (`GET /ai-usage/ledger`, gated by `UserOrInternal` — permits direct user sessions, user API keys, code-mode `ScopedMacroApiJwt`, agent teammates using their own user API key, explicit account-manager grants matching `/ai-billing/summary`, and internal callers acting for a user; rejects bot and harness credentials with `403`, and unauthenticated or identityless internal callers with `401`) and admin-only cost summaries / model re-pricing (`/ai-cost/*`).
- `models`: HTTP representations of usage and ledger entries.
