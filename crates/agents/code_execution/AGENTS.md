# code_execution

## What it is

Bounded JavaScript execution for agent code mode. `code_execution_core` owns
the domain contracts; `code_execution_outbound` runs code in Deno.

## Start here

- [`core/`](core/AGENTS.md): `code_execution_core`, the domain: models, ports and services. No I/O.
- [`outbound/`](outbound/AGENTS.md): `code_execution_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.

## Scope

- Not here: everything else; it lives in the layer crates above.
