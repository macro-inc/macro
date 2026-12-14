# harnesses_core

The domain: models, ports and services. No I/O. Family guide: [`harnesses`](../AGENTS.md).

## Map

- `account_logins`: Provider accounts signed in on machines.
- `models`: Domain models.
- `ports`: Ports connecting the domain to its adapters.
- `service`: Domain service implementation.
- `tokens`: Pairing code, device secret, and harness token generation.

## Checks

- `just rust-check -p harnesses_core --no-default-features` verifies the daemon's schema-free build.
