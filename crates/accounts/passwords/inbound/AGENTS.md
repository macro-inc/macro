# passwords_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`passwords`](../AGENTS.md).

## Map

- `agent_router`: Agent vault routes and the human review routes for agent access.
- `router`: Thin HTTP mapping: human authentication and CSRF at the edge, policy in PasswordService.
- `import`: Bounded human-only import endpoint.
