# crm_core

## What it is

Part of `crm` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Owns models, ports, authorization factories and pure policy.
- Authenticated receipt factories preserve lookup, permission validation and
  mint order. Internal factories retain the supplied typed capability and
  derive team facts from the checked port.
- Storage repeats pure email-rule reference validation under its locks.
- Domain service tests use a local no-op metadata fake.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p crm_core --all-features --tests`
