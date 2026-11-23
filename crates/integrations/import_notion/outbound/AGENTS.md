# import_notion_outbound

## What it is

Part of `import_notion` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `import_notion_core`.
- Used by: the `import_notion` facade and composition roots.

## Checks

- `cargo check -p import_notion_outbound --all-features --tests`

## Activation and fixtures

- Keep normal `connectors` and its API re-exports: its legacy provider/default
  request must remain outside the pure core. Do not replace it with a core-only
  dependency without explicitly qualifying the activation change.
- Provider wire fixtures live in `outbound/fixtures`; tests retain every payload.
