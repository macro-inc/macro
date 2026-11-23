# agent_api_keys_outbound

## What it is

The Postgres, KMS and billing-plan adapters implementing
`agent_api_keys_core` ports. The facade re-exports this crate as
`agent_api_keys::outbound`.

## Start here

- `src/pg.rs`: stored keys joined to the current bot/configuration.
- `src/kms.rs`: encryption/decryption through the cursor-key cipher seam.
- `src/plans.rs`: billing entitlements returned through `KeyPlans`.

## Boundaries

- Depends inward on `agent_api_keys_core`; key eligibility stays in its service.
- Composition roots construct these adapters; pure core callers do not.

## Checks

- `cargo check -p agent_api_keys_outbound --all-features`.
- `cargo test -p agent_api_keys_outbound --lib` (`SQLX_OFFLINE` unset; verified owned test database required).
