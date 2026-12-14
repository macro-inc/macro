# upstream_error

Classifies third-party failures (GitHub, FusionAuth, ...) so they reach clients
as 502/503 with an actionable message, not a 500 that blames our code. An
outbound adapter maps a provider's 5xx, 429, unreachable host or undecodable
body through `UpstreamFailure::from_status` (after the 4xx the endpoint
documents) or `from_transport`; the domain error carries an
`Upstream(UpstreamError)` variant; the inbound adapter answers it with
`into_response()` (503 plus `Retry-After` when throttled, or 502). Connection
state the user can fix (not linked, grant revoked) stays each domain's own 4xx.

## Checks

- `just rust-test -p upstream_error`; `just check` runs
  `rules/ast-grep/rust-fusionauth-classify-transport.yml`, which fails a
  FusionAuth `send()`/`json()`/`text()` mapped to anything but
  `FusionAuthClientError::transport`.

## Gotchas

- `src/domain/**` may hold `UpstreamError` but must not see axum: depend with
  `default-features = false` there and enable `axum` only where the inbound
  adapter lives.
- GitHub's primary rate limit is a 403 with `x-ratelimit-remaining: 0`, which
  `from_status` cannot see; the GitHub adapter detects it first.
- `service` is user-facing ("GitHub", "Google", "The sign-in service"), not a
  log tag: `fusionauth` reports Google token refresh failures as "Google".
