# call_outbound

## What it is

Part of `call` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `call_core`; SQLx errors map locally to the original domain
  Internal variant. Typed team-share outcomes remain unchanged. Enrollment
  integration coverage uses a default-off core test wrapper and unchanged fixtures.
- Used by: the `call` facade and composition roots.

## Checks

- `cargo check -p call_outbound --all-features --tests`
