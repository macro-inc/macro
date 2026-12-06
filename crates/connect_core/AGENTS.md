# connect_core

## What it is

Macro Connect's shared kernel: the domain `Error` every context returns and
`api_error` maps, `CustomerApiKey` and `Grant`, the vendor retry policy, the
customer-key route patterns the meter keys on, and the ports one context calls
another through (`Grants`, `SlackBots`, `SlackHome`, `Disconnects`).

## Scope

- Owns: what more than one Connect context needs and none owns.
- Not here: a context's own models or ports → that context's crate.

## Boundaries

- Depends on `connect_client` (wire types, feature `inbound`) and nothing else
  of Connect's. Every other Connect crate depends on it.
- Ports here are what keep contexts from compiling against each other: add a
  method or a port rather than a dependency between context crates.

## Gotchas

- `#![deny(missing_docs)]`: document every public item.
- The ports are held as `Arc<dyn ...>`, hence `#[async_trait]` (CS-60); their
  signatures are frozen while the store and platform moves are open.
- `test-support` shortens `vendor::BACKOFF` for tests in other crates; a
  deploy build never enables it.
