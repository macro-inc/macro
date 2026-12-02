# email_api_client

## What it is

Part of the Email feature: a facade over the split email provider crates, the
provider-neutral contracts and the Gmail and Outlook adapters. It only re-
exports its layer crates: `email_api_client::domain` is `email_api_client_core`,
`email_api_client::outbound` is `email_api_client_outbound`.

## Start here

- [`core/`](core/AGENTS.md): `email_api_client_core`, the domain: models, ports and services. No I/O.
- [`outbound/`](outbound/AGENTS.md): `email_api_client_outbound`, the outbound adapters behind the core's ports: storage, queues and external clients.

## Scope

- Owns: nothing but the re-exports.
- Not here: everything else; it lives in the layer crates above.
