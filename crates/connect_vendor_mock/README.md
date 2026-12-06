# connect_vendor_mock

A stateful mock of one vendor: its OAuth server and its MCP endpoint (or, for
an API connector, its REST API; for a vendor whose REST API takes only users'
keys, that API's key check too), on `127.0.0.1`. Connect's integration tests
and fuzzing run against these instead of real vendors.

A mock is built from a profile, `crates/connect_vendor_mock/profiles/<app>.toml`, whose
values come from the vendor's docs and from recorded responses in
`crates/connect_vendor_mock/observations/<app>/`. The mock adds no vendor behaviour of its
own; where a profile is silent it follows the RFC, and the places it had to
choose are listed under [Choices](#choices).

```rust
let profile = load_profile(&profiles_dir().join("linear.toml"))?;
let mock = MockVendor::start(profile).await.with_client("client-id", Some("client-secret"));

// Point Connect's registry entry at mock.mcp_url(), start a connect session,
// then answer the vendor's consent screen as the user:
let callback = mock.consent(&authorization_url, None).await;

mock.advance(Duration::from_secs(86_400));        // the access token has expired
mock.fault(Fault::TokenError("invalid_grant".into()), 1);
assert_eq!(mock.recorded().refreshes, 0);
```

## What it serves

Every vendor host becomes the mock's one origin; paths stay as the vendor has
them. `load_profile` refuses a profile whose MCP path is also one of its
OAuth endpoints' paths.

| Endpoint | Behaviour |
| --- | --- |
| Protected-resource metadata | At the path the vendor's challenge names; otherwise under the MCP path and at the root. |
| Authorization-server metadata | At both RFC 8414 forms for the issuer's path, and at `openid-configuration` when the observation is OpenID Provider metadata. |
| Registration (RFC 7591) | Only when the metadata names one. Enforces `dcr_required_fields`; issues a secret unless the method is `none`. |
| Authorization | `GET` shows a consent page, an error page (unknown client, bad redirect URI), or redirects with an error. `consent`, `try_consent`, and `deny` are the user. |
| Token | `authorization_code` and `refresh_token`, with the profile's client authentication, lifetimes, refresh mode, response format, error style, and recorded errors. |
| Revocation (RFC 7009) | At the vendor's endpoint, at the token endpoint when they are the same URL, or at `/revoke` when the metadata names none. |
| MCP | `initialize`, `ping`, `tools/list` (two read-only tools), `tools/call`, notifications. JSON responses, no stream, no sessions. |
| Drive (`discovery.api_only`) | The Drive v3 and Docs v1 calls Connect's `google_drive` connector makes, over three synthetic files. `fields` is ignored. |
| Key-only API (`api_key`) | The one read Connect checks a user's key with (the registry's `api_key.check_url`), at its path on the mock's origin. The mock issues one key starting with the profile's `prefix` (`MockVendor::api_key`, and `api_key` in the manifest); that key gets the recorded `accepted` answer, and anything else, the vendor's own OAuth tokens included, the recorded `refused` one. |

## Clock, faults, counters

- The clock starts at zero and moves only with `advance`. Codes (ten
  minutes), access tokens, refresh tokens, rotation grace, and rate-limit
  windows all read it. A vendor's "5 requests a second" is therefore five
  requests until the test advances a second; `without_rate_limit` lifts the
  limit for tests that are not about it.
- `fault(fault, times)` arms a fault for the next `times` requests it
  matches. `ForgetClients` and `RevokeAll` happen at the vendor when the next
  such request arrives, then that request is answered as usual.
- `recorded()` holds counts, grant types, auth methods, and scopes: never a
  token, code, key, or secret. `api_key_requests` counts reads of a key-only
  API, whatever key they carried.

## Choices

Where neither a profile field nor an observation decides, the mock does this:

- PKCE is required when the metadata advertises `S256`, except for an API
  connector, whose flow in Connect is a confidential client's without PKCE.
- A CIMD vendor accepts any https URL with a path as a client id without
  fetching it: tests have no outside network.
- A client configured with `with_client` may use any https or loopback
  redirect URI; a DCR client only the ones it registered.
- A static refresh returns no `refresh_token`. A rotating one returns a new
  token; the old one, inside `rotation_grace_seconds`, answers with that same
  replacement, and after it revokes the grant.
- Revoking either token ends the whole grant. A second use of a code revokes
  what the first use was given.
- A vendor that challenges on `tools/call` answers `initialize`, `ping`, and
  `tools/list` without a token, and `405` to `GET`. The recorded challenge is
  empty, so an unauthenticated `tools/call` gets `api.expired_token`. A token
  that no longer works is refused on every method.
- A token error the profile does not record is built in the profile's
  `error_style`. A recorded body that is a bare string is sent as text.
- Consent is one default vendor user's unless a test names one
  (`try_consent_as`, or `user` in the control API's consent). Users differ
  only at a `token.workers_oauth_provider` vendor, whose tokens are
  `userId:grantId:secret` and where a new consent revokes the same user's
  older grants to the same client (for a CIMD client, the same client and
  redirect URI), as Cloudflare's workers-oauth-provider does by default.
- A key-only API serves only its check read, and takes `GET` alone. Its
  answers come from `crates/connect_vendor_mock/observations/<app>/api_key.json`: the
  refusal as the vendor recorded it, and the success in the documented shape
  around synthetic records. A missing or wrong key gets the same refusal as
  an OAuth token, and the key never expires: users revoke keys at the vendor,
  which no test does.
- `token.extra_fields` are written last, so a profile can restate a standard
  field the vendor's way (`token_type = "bearer"`).

## Tests

`cargo nextest run -p connect_vendor_mock` runs the unit tests and
`tests/it/`, which drives the mock over HTTP with the synthetic profiles and
observations in `tests/fixtures/` (no real vendor's values). One test loads
every profile in `crates/connect_vendor_mock/profiles/` and takes a connection through
registration, consent, exchange, an API call, refresh, and revocation on each;
it passes without doing anything while that directory does not exist.
