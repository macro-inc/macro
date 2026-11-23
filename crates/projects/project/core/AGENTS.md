# project_core

## What it is

Part of `project` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

- Domain dependencies use the owning access, activity, and broker core types.
- `schema` activates `macro_user_id/schema` with the model schema derives;
  `toolset` enables the model JsonSchema derives without a tool runtime.

## Checks

- `cargo check -p project_core --all-features --tests`
