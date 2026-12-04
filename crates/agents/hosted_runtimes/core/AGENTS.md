# hosted_runtimes_core

## What it is

Part of `hosted_runtimes` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p hosted_runtimes_core --no-default-features` verifies the daemon's schema-free build.
- `cargo check -p hosted_runtimes_core --all-features --tests`
