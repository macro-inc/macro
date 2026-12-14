# entity_registry_core

The domain: models, ports and services. No I/O. Family guide: [`entity_registry`](../AGENTS.md).

## Map

- `creation_principal`: Who an authenticated caller creates entities as.
- `models`: Read-side registry records.
- `owner_grant_policy`: Direct owner grants derived from the recorded owner, not the creating actor.
- `ports`: Registry read and owner-grant fact ports.
- `service`: Registry service implementation.

## Scope

- Owns owner-grant expansion, principal choice, and registry read ports.
- Authentication facts come from `macro_authorization_core::models`; the
  core never activates credential adapters or extractors.
- Root convenience exports keep the original nominal shared types.
- Compatibility feature aliases `axum` and `postgres` activate no adapters
  or SQLx traits here.

## Checks

- `just rust-test -p entity_registry_core --all-features`
