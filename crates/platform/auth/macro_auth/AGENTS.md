# macro_auth

Low-level JWT and internal-credential primitives: decoding Macro API tokens,
validating the internal API key, and the Axum JWT-decode middleware. Deciding
whether a request is authorized belongs to `macro_authorization`: no
principals, policies or 403s here. Check: `just rust-test -p macro_auth`.

## Gotchas

- `src/credential.rs` (`request_credential`) is the one reading of which
  credential a request authenticates with and every user token it carries,
  from every source; `macro_authorization` and `agent_correlation` read it from
  the request's extensions. A repeated cookie authenticates with the last;
  `AccessTokenExtractor` takes the first bearer, else the last cookie. A
  cookie naming the access-token cookie that can't be read as it (another
  case, no value, undecodable) is `UnreadableCookie`: refused, never none.
- Tokens may carry signed `agent_id` (with an `agent_via` client label),
  `routine_id` (loop protection), `agent_correlation_id` and `agent_session_id`:
  attribution only, never extra authorization. Only key-holders signing for a
  verified context set them, never from request input.
- Code-mode credentials in a narrower scope, and routine dry runs (`dry_run`),
  sign `agent_scope` so services with no database can enforce it; it only
  narrows what the credential may do. An artifact page's credential, signed
  only by `authentication_service`'s internal issuing route, signs
  `artifact_id` beside an artifact scope (`artifact_view`, `artifact_use`).
