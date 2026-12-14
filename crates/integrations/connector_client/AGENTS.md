# connector_client

Macro's OAuth client for the connector (FAPI 2.0 + DPoP + `private_key_jwt`,
Grant Management, RAR, RFC 7009, SETs). Standalone on purpose: no Macro
domain crate, so the connector's own repository (macro-inc/connect, closed
source) can vendor it and run its suites through it. The wire contract is
in `src/wire.rs`; the KMS `Signer` lives in `integrations_outbound`
(`connector::signing`). Only `integrations_outbound` uses it.

## Checks

- `just rust-test -p connector_client`.

## Gotchas

- Read every endpoint from the metadata; never build an endpoint URL. The
  issuer is a string compared exactly (no trailing slash): it is the client
  assertion's `aud` and the redirect's `iss`.
- Every assertion and proof is fresh (new `jti`), including a
  `use_dpop_nonce` retry; never cache one. Each call retries a nonce demand
  once.
- Only a `DPoP` `WWW-Authenticate` challenge is the connector's; a provider's
  own 401 (Bearer or none) passes through the proxy as its answer.
- Apps are reached only at `/proxy/<provider>/api/<vendor path>` (REST) and
  `/proxy/<provider>/mcp/<server>` (MCP), built from the proxy endpoint;
  `GET /providers` names no URLs, only `api` and the MCP server names. Never
  send `Base-Url-Override` (the proxy refuses it).
- Proxy paths go byte for byte: a path `url::Url` would rewrite (dot
  segments, raw or encoded; characters it percent-encodes) is refused, since
  the rewritten path can name another route.
- Use each provider's absolute `icon_url` unchanged; it names a public SVG
  asset, not a public catalog or app page. Missing icons are allowed.
- Never log a token, code, verifier, assertion, proof or request body;
  `Secret` redacts `Debug` and zeroizes. A refusal logs the connector's own
  words instead (OAuth `error`, `error_description`, `error_uri`; a marked
  answer's `invalid` message), through `loggable` (one line, cut short);
  error values and their `Display` keep only the code.
- Keys are never pinned either way: the connector reads Macro's client keys
  from `/connectors/jwks.json` (the agent harness), and Macro reads the
  connector's event keys from its `/jwks.json` (`src/keys.rs`). Publishing
  and rotating: [docs/runbooks/connector-client-keys.md](../../../docs/runbooks/connector-client-keys.md).
