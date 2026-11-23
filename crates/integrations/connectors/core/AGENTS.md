# connectors_core

## What it is

Part of `connectors` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports, the connection rules, the services and the tool request/response types. No I/O: the live MCP session and toolset come in through the `McpRuntime` port.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p connectors_core --all-features --tests`
- `cargo test -p connectors_core`
