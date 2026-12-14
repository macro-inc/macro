# local_e2e_test_support

Test-only helpers for the Rust local end-to-end tests in
`crates/testing/local_e2e`: local service URLs, local Macro API JWTs,
the xtask instance env file (`LOCAL_E2E_ENV_FILE`, falling back to `.env`), and
fixtures from `tooling/seed_cli/seed`. Also hosts the local-only
`generate_local_e2e_token` CLI (`src/bin/generate_local_e2e_token/{main,inbound,core,outbound}.rs`).
Never used by production services.

## Checks

- `just rust-test -p local_e2e_test_support` runs unit and subprocess CLI tests
  without a live stack.
- `just local-e2e-rust` starts and seeds an isolated named stack first; don't
  run the `local_e2e` integration suite without it.

## Gotchas

- `src/services.rs` refuses non-local URLs, including `LOCAL_E2E_<SERVICE>_URL`
  overrides, so tests can't mutate shared dev services. Never bypass the harness
  to run them against a shared environment.
- `generate_local_e2e_token` is strictly local-only (no `--env` flag) and must
  emit only the bare JWT plus a single trailing newline on stdout with empty
  stderr on success, because `apps/web/scripts/generate-local-e2e-token.ts` and
  `tooling/scripts/claude-local-mcp.sh` capture stdout directly.
