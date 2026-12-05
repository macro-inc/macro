# import_tracker_core

The domain: models, ports and services. No I/O. Family guide: [`import_tracker`](../AGENTS.md).

## Map

- `model`: Workspace models.

## Contract

- Owns the existing source-neutral `model` declarations and read ports.
- No connector, transport, or provider dependency belongs in the core.
