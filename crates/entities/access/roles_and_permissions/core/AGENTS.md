# roles_and_permissions_core

The domain: models, ports and services. No I/O. Family guide: [the group index](../../../AGENTS.md).

## Map

- `model`: Contains the models for roles and permissions
- `port`: Contains the port logic for roles and permissions
- `service`: Contains the service logic for roles and permissions

## Scope

- Owns role and permission models plus subscription role policy.
- `model`, `port` and `service` are available from the core package.

## Checks

- `just rust-test -p roles_and_permissions_core`
