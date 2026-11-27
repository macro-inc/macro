# github_inbound

## What it is

Part of `github` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `github_core`.
- `GithubApiError` owns the domain-error HTTP mapping. Keep handlers returning
  core errors and adapt them at route registration; core must not depend on Axum.
- Used by: the `github` facade and composition roots.

## Checks

- `cargo check -p github_inbound --all-features --tests`
- `cargo test -p github_inbound --all-features` covers callback/webhook routes
  and the indistinguishable installation-refusal response bytes.
