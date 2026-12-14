# entity_registry_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`entity_registry`](../AGENTS.md).

## Scope

- Owns principal extraction and the original forbidden response mapping.
- Core resolves owner/principal policy; no constructor or receipt is widened.

## Checks

- `just rust-test -p entity_registry_inbound --all-features`
