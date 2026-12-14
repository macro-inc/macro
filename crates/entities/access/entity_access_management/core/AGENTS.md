# entity_access_management_core

The domain: models, ports and services. No I/O. Family guide: [`entity_access_management`](../AGENTS.md).

## Map

- `models`: Domain models for entity access management.
- `ports`: Port definitions for entity access management.
- `service`: Entity access management service implementation.

## Scope

- Keeps service validation and orchestration behind repository ports; no I/O.
- The core package exposes the repository/service traits and implementation.

## Checks

- `just rust-test -p entity_access_management_core`
