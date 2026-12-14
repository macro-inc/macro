# macro_tower_layers

## What it is

Provides shared Tower layers and helpers for trace propagation, request IDs and response instrumentation.

## Start here

- [src/lib.rs](src/lib.rs)

## Gotchas

- `ResponseHooks` closures run on the request's task once the response is
  ready (or with no status when it is dropped): keep them quick, hand I/O to a
  channel.

## Checks

- `just rust-test -p macro_tower_layers`
