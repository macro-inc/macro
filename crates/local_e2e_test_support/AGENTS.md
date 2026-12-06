# local_e2e_test_support

Test-only helpers for the Rust local end-to-end tests in
`crates/integration_tests/local_e2e`: local service URLs, local Macro API JWTs,
the xtask instance env file (`LOCAL_E2E_ENV_FILE`, falling back to `.env`), and
fixtures from `tooling/seed_cli/seed`. Never used by production services.

## Checks

- `just local-e2e-rust` starts and seeds an isolated named stack first; don't
  run these tests without it.

## Gotchas

- `src/services.rs` refuses non-local URLs, including `LOCAL_E2E_<SERVICE>_URL`
  overrides, so tests can't mutate shared dev services. Never bypass the harness
  to run them against a shared environment.
