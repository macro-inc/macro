# project_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`project`](../AGENTS.md).

## Map

- `axum_router`: Axum router for initiative endpoints.
- `toolset`: Workflow tools for projects (the initiative domain), separate from folder tools.

## Boundaries

- HTTP response rendering wraps domain failures in `InitiativeApiError`;
  public handlers retain their domain result types and route adapters forward
  the same extractors in the same order.
