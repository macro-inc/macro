# import_drive_core

## What it is

Part of `import_drive` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and `import_core`, which reads a
  Drive through the `DriveConnections` port.

## Checks

- `cargo check -p import_drive_core --all-features --tests`
