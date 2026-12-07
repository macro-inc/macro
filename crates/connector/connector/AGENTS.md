# connector

The connector service, as a hexagonal family. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md) (the grant migration job).

## Gotchas

- No credential for a user's app ever leaves the service: no inbound port
  returns a token, key or password. Callers ask the service to make the call.
- Every inbound call acts for a `MacroUserId`. Over HTTP it comes only from a
  verified Macro user token, never from a path or body.
- The core never branches on provider or auth mode; every provider difference
  is one of the parts in `core/src/provider.rs`.
- The interfaces in `core/src` (`ports`, `provider`, `model`, `provider_def`) change only through the family's
  maintainer; adapters and pipelines code against them.

## Checks

- `cargo test -p connector_core`

## Interface changes

Changes to the frozen interfaces (`core/src/ports`, `provider.rs`,
`provider_def.rs`, `model.rs`) after Eric approved them on 2026-12-06, each
with why. Only the project manager makes them.

- 2026-12-06: `rustfmt` applied to the frozen files; formatting only, no
  token changed. Why: `cargo fmt --check` must be clean for the connector
  crates.

- 2026-12-06: `ConnectDef::McpOauth` gains `scopes` and `params` (both
  optional, same meaning as in `Oauth2Code`). Why: Macro Connect sends
  per-app scopes (Airtable, Trello, Typeform, Coda, Exa, Float…) and fixed
  parameters (Granola's `prompt=login`) on MCP authorizations, and the URL
  goldens require the same authorize URLs.
