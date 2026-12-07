# connector: interface changes

Changes to the frozen interfaces (`core/src/ports`, `provider.rs`,
`provider_def.rs`, `model.rs`) after the project owner approved them on 2026-12-06, each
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
  The project owner approved this change.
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
- 2026-12-07: docs of `Proxy`, `Endpoints::resolve` and
  `ApiDef::allowed_hosts`: an absolute https URL on the base URL's own host
  is now taken as a path under the base (no signature change). Why: Macro's
  importers and Granola send absolute URLs (`https://api.notion.com/v1/search`)
  through `Base-Url-Override`, and providers list no `allowed_hosts` for
  their own base host. Requested by the launch manager.
- 2026-12-07: `StoredConnection::issued_at: Option<u64>` (when the sealed
  credential was obtained; `None` when unknown) and
  `ConnectionRepo::swap_sealed(.., expires_at, issued_at)`, stored by the
  Postgres repo in a new nullable `connections.issued_at` column. Why: a
  token living less than the sweep's horizon (Coda's, about six minutes,
  against 900 s) was refreshed on every round; with its lifetime known it
  is due at `min(horizon, lifetime / 2)` before expiry. Approved by the
  launch manager.
- 2026-12-07: `provider::Revocation { Revoked, NotRevocable }`, and
  `Revoker::revoke` returns `Result<Revocation>` (was `Result<()>`). Why:
  disconnect recorded "revoked" when nothing was sent (`revoke_never`, an
  MCP authorization server with no `revocation_endpoint`); its span now
  says `revoked`, `not_revocable` or `failed`. Approved by the launch
  manager.
- 2026-12-07: `model::RevokeOutcome { Revoked, NotRevocable, Failed }`;
  `Connections::disconnect` returns `Result<RevokeOutcome>` (was
  `Result<()>`); `Event::Disconnected` gains `revoke: Option<RevokeOutcome>`
  (`None` only in events sent before). The edge's `DELETE /connections/{id}`
  answers 200 `{"revoke": "revoked" | "not_revocable" | "failed"}` (was
  204). Why: deleting a connection doesn't revoke the grant at the vendor
  (CS-72), and Macro's disconnect UI must be able to say when it wasn't.
  Approved by the launch manager.
- 2026-12-07: `IdentifyDef::tool: Option<IdentifyToolDef { name, arguments }>`
  (optional, additive). Why: an MCP connection's account was the server, so
  a second account at the same server replaced the first's grant and Macro
  showed the server's host as the label; a definition can now name the tool
  that says who consented (`account_id`/`label` point into its result).
  Approved by the launch manager.
