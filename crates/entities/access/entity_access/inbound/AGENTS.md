# entity_access_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`entity_access`](../AGENTS.md).

## Map

- `axum_extractors`: Axum extractors for entity access control.
- `preview`: Maps a batch preview route's caller onto the core preview policy.

## Boundaries

- Verify credentials and classify identity-less internal services here; pass
  the corresponding typed target to core receipt policy. Keep acting-user and
  bot paths on their existing scoped access checks.
