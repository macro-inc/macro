# call_inbound

## What it is

Part of `call` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `call_core`; the local HTTP error wrapper preserves the domain
  error mapping without giving core an HTTP dependency. Soup is an unconditional
  module; HTTP and tool adapters retain their own feature gates.
- Used by: the `call` facade and composition roots.

## Checks

- `cargo check -p call_inbound --all-features --tests`
