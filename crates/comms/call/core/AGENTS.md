# call_core

## What it is

Part of `call` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No direct adapter I/O.

## Boundaries

- Models, lifecycle and access policy use canonical core contracts with defaults
  disabled. `ports` enables services, import entry points and typed authorization.
  Schema and orchestration dependencies can have transitive I/O activation;
  this boundary excludes direct adapter imports, not the entire transitive closure.
- `test-utils` is default-off and supplies generated mock ports plus a test-only
  delegation to the private production enrollment helper. Adapter dev-dependencies
  opt in; keep SQLx fixtures, pools and adapters out of core tests.
- `models::permitted_team_memory_intent` remains the single ports-gated policy
  function; the database lifecycle adapter calls it across the crate boundary.
- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p call_core --all-features --tests`
