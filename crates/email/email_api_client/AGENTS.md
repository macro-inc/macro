# email_api_client

## What it is

Provider-neutral email contracts in `email_api_client_core` and Gmail and
Outlook implementations in `email_api_client_outbound`.

## Start here

- [`core/`](core/AGENTS.md): `email_api_client_core`, the domain: models, ports and services. No I/O.
- [`outbound/`](outbound/AGENTS.md): `email_api_client_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.

## Scope

- Owns: nothing but the re-exports.
- Not here: everything else; it lives in the layer crates above.
