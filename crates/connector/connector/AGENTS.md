# connector

The connector service, as a hexagonal family. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md), [`cli`](cli/AGENTS.md) (the grant migration job).

## Gotchas

- No credential for a user's app ever leaves the service: no inbound port
  returns a token, key or password. Callers ask the service to make the call.
- Every inbound call acts for a `MacroUserId`. Over HTTP it comes only from a
  verified connector token (`connector_token`, via `MacroTokens`), never
  from a path or body.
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
- 2026-12-06: `Connect::confirm(user, session, code) -> Connection`
  (default: `Unavailable`, fail closed). Why: review #1 finding A, login
  CSRF: hosted flows weren't bound to the Macro user who started them, so a
  forwarded connect link stored the victim's grant under the attacker's
  account. Per RFC 6749 §10.12 and RFC 9700 §4.7 the callback now parks the
  grant and Macro's signed-in web app confirms it with a one-time code.
  Eric approved this change.
- 2026-12-06: `Caller` (user, and the token's `agent_id`, `routine_id`,
  `token_id`), `MacroTokens::verify_caller` and `Proxy::call_as` (both
  defaulting to the user alone), and optional `agent_id`, `routine_id`,
  `token_id` on `AuditEntry`. Additive. Why: D4, the connector token
  replaces Macro's JWTs at the edge, and the audit must say which agent or
  routine made a call and with which token. Approved by the launch manager
  per D4.
- 2026-12-06: `SessionRepo::swap_state(id, expected, new) -> bool`
  (default: `Unavailable`, never a racing read-then-write). Why:
  `Connect::confirm` spent the parked grant with a read, a check and
  `set_state`, so two confirms at once could both store and publish
  `Connected` twice; it now spends it with a compare-and-swap and the loser
  is `Invalid`. Approved by the launch manager.
