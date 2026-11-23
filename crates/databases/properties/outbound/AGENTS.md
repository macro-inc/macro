# properties_outbound

## What it is

Part of `properties` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `properties_core`.
- Used by: the `properties` facade and composition roots.

## Storage types

- `src/pg_codec.rs` owns PostgreSQL `PgDataType` and `PgEntityType` wrappers
  around the original `properties_types` enums. Keep domain ports and response
  DTOs on those original types; convert at persistence boundaries.
- The codecs preserve enum labels, scalar and array type names, strict decoding
  and null encoding. Their pure tests live in `src/pg_codec/test.rs`.
- Other persistence adapters may reuse these hidden storage wrappers. Domain
  cores must not depend on this adapter to obtain a property model.

## Checks

- `cargo check -p properties_outbound --all-features --tests`
