# code_execution

## What it is

Part of agent code mode: a facade over the split bounded JavaScript execution
crates, the domain half and the Deno runner. It only re-exports its layer
crates: `code_execution::domain` is `code_execution_core`,
`code_execution::outbound` is `code_execution_outbound`.

## Start here

- [`core/`](core/AGENTS.md): `code_execution_core`, the domain: models, ports and services. No I/O.
- [`outbound/`](outbound/AGENTS.md): `code_execution_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.

## Scope

- Owns: nothing but the re-exports.
- Not here: everything else; it lives in the layer crates above.
