# Local E2E integration tests

These tests run against the deterministic local E2E stack and seed data.

```bash
just local-e2e-rust
```

The tests are `#[ignore]` so normal workspace test runs do not require Docker
services. The command starts an isolated named stack through the xtask local
orchestrator, seeds it, and supplies its generated env and proxy URLs to
`local_e2e_test_support`. The fixtures are the same files used by `seed_cli`
and Playwright.

## Scoped bot entity access

`bot_entity_access` connects directly to MacroDB to create an isolated
team-owned bot, token, channels, and document grants, then exercises DSS's
`/entity/{entity_type}/{entity_id}/permissions` endpoint under team and user
scope. It uses random UUIDs and removes its rows after verification.

Compile the test without requiring the local stack:

```bash
nix develop --command just rust-test -p local_e2e --test bot_entity_access --no-run
```

To run it against an already-running local stack:

```bash
nix develop --command just rust-test -p local_e2e --test bot_entity_access -- --ignored --nocapture
```

The test reads `LOCAL_E2E_DATABASE_URL` and
`LOCAL_E2E_DOCUMENT_STORAGE_URL`, falling back to the standard local MacroDB
and DSS addresses.

## Email-code signup

`email_code_signup` signs up a referrer through the email code, seeds a team
whose auto-join domain is a fresh domain, then requests a code for a new address
at that domain with the referrer's code. Requesting the code must neither join
the team nor track the referral; using the code must do both. It needs the
authentication service built with `return_passwordless_code` (the local stack's
default), reads `LOCAL_E2E_AUTHENTICATION_URL` (the proxy's `/auth`, falling
back to the service's local port) and `LOCAL_E2E_DATABASE_URL`, and removes
the team it seeded; the accounts it creates use unique addresses and stay.

## Code execution sandbox

`code_execution_sandbox` calls the public MCP's `ExecuteCode` as the seeded
user and checks that the program ran in the code execution service's
bubblewrap sandbox (its working directory is `/sandbox/run`), that every
escape probe in `tests/fixtures/code_execution/` fails, that a memory and
scratch flood ends at the memory limit without hurting the next run, that a
dropped call's sandbox is torn down (`live_sandboxes` on the service's
`/health` returns to 0), and that runs fail closed while the service is
stopped. That last test stops and restarts the service's container with
`docker`, so the others wait for it.

It reads `LOCAL_E2E_MCP_URL`, `LOCAL_E2E_CODE_EXECUTION_HEALTH_URL` and
`LOCAL_E2E_COMPOSE_PROJECT` (set by `just local-e2e-rust`), falling back to
the default instance's addresses.

```bash
nix develop --command just rust-test -p local_e2e --test code_execution_sandbox -- --ignored --nocapture
```
