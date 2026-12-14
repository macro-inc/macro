# access_requests_core

The domain: models, ports and services. No I/O. Family guide: [`access_requests`](../AGENTS.md).

## Map

- `models`: Public request contracts and workflow values.
- `ports`: Persistence and delivery boundaries.
- `service`: Access request policy.

## Scope

- Owns reviewer authority, cooldowns, grant transitions, and delivery contracts.
- All modules are ungated; access ports retain their owning nominal types.

## Checks

- `just rust-test -p access_requests_core`
