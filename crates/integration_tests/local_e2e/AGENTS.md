# local_e2e (crates/integration_tests/local_e2e)

Full-stack Rust tests (package `local_e2e_integration_tests`) against an
isolated local stack from the xtask local orchestrator, seeded with the same
fixtures `seed_cli` and Playwright use. `README.md` covers fresh vs. running
stacks and the `LOCAL_E2E_*` URLs the tests read.

## Checks

- `just local-e2e-rust`: the full suite against a fresh isolated stack.
- Every test is `#[ignore]`d so workspace runs skip it. Against a running
  stack: `nix develop --command cargo test -p local_e2e_integration_tests
  --test <name> -- --ignored --nocapture`; add `--no-run` instead to only
  compile it.
