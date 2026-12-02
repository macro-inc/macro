# soup_realtime

## What it is

Part of the Soup query feature (Home/Recent/Signal): a facade over the split
realtime Soup crates, which keep cached Soup results live. It only re-exports
its layer crates: `soup_realtime::domain` is `soup_realtime_core`,
`soup_realtime::inbound` is `soup_realtime_inbound`, `soup_realtime::outbound`
is `soup_realtime_outbound`.

## Start here

- [`core/`](core/AGENTS.md): `soup_realtime_core`, the domain: models, ports and services. No I/O.
- [`inbound/`](inbound/AGENTS.md): `soup_realtime_inbound`, the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
- [`outbound/`](outbound/AGENTS.md): `soup_realtime_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.

## Scope

- Owns: nothing but the re-exports.
- Not here: everything else; it lives in the layer crates above.
