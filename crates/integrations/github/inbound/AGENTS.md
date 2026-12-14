# github_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`github`](../AGENTS.md).

## Map

- `github_sync_router`: Github sync router for redirecting users to the github sync app installation page.
- `pull_request_index_router`: Internal route that writes typed rows for stored GitHub pull requests, one page of installations per call.

## Boundaries

- `GithubApiError` owns the domain-error HTTP mapping. Keep handlers returning
  core errors and adapt them at route registration; core must not depend on Axum.

## Checks

- `just rust-test -p github_inbound --all-features` covers callback/webhook routes
  and the indistinguishable installation-refusal response bytes.
