# Vendor profiles

One file per live app, `<app>.toml`: what that vendor's OAuth server and API
do, written down so `connect_vendor_mock` can imitate it. A profile is the
`Profile` type in `crates/connect_vendor_mock/src/profile.rs`; its field docs
are the schema.

Every value comes from one of two places, and the profile's `sources` lists
both:

- a recorded response in `crates/connect_vendor_mock/observations/<app>/`;
- the vendor's own docs, as facts in that directory's `docs.json`, cited by URL.

Nothing is invented. A live app without a profile fails CI.

## Where each value comes from

| Value | Source |
| --- | --- |
| `discovery.challenge_on` | `metadata.json`: `initialize_status` 401 is `initialize`, 200 is `tools_call`. |
| `registration.kind`, `discovery.api_only` | `crates/connect_registry/apps/<app>/app.toml`: `client_registration`, `connector = "api"`. |
| `registration.token_endpoint_auth_methods` | `metadata.json`: `token_endpoint_auth_methods_supported`, in its order. |
| `token.errors` | `token_error.json`, verbatim, then `docs.json`. |
| Lifetimes, rotation, scopes, rate limits, expired tokens | `docs.json`. |

## Conventions

- Undocumented means absent. Leave the key out (`rate_limit`, a lifetime,
  `www_authenticate`, a body) and say `undocumented` in a comment where it
  would be. Never fill in a plausible number.
- When a doc and an observation disagree, the observation wins; a comment
  says what the doc claimed.
- `token.errors` is keyed by the OAuth situation, and the body is whatever the
  vendor answers in it: Slack's `invalid_refresh_token` and Atlassian's
  `unauthorized_client` are both under `invalid_grant`. Every profile has
  `invalid_grant`. When neither source has its body, it is the RFC 6749 shape
  (`{ error = "invalid_grant" }`, 400), with a comment that it is not recorded.
- Some fields have no absent form, so an undocumented value takes the choice
  that claims least, with a comment:
  - `token.refresh`: `static` when a refresh token is known to exist and
    rotation is not documented.
  - `token.scope_in_response`: `omitted` when the response's `scope` is not
    documented; `space_separated` when it is and its separator is not.
  - `api.expired_token.status`: 401, the status `metadata.json` records for a
    request without a valid token.
- A rate limit is the lowest documented tier, so the mock is never laxer than
  the vendor, and the comment names the others (Slack's explains its
  exception). A quota in points or units counts a request as one. Headers
  whose value is a timestamp are left out and named in a comment: a header
  value can only carry `{seconds}`.
- Identifiers in `token.extra_fields` are synthetic (`mock-…`). No real
  account, workspace or token goes in a profile.
- Apps on one OAuth server stay consistent: Google's seven, Datadog's two.

## Adding a profile for a new app

1. Record the observations: `connect/tooling/calibrate.sh` writes
   `crates/connect_vendor_mock/observations/<app>/metadata.json` and `token_error.json`,
   with one polite request of each kind. See
   [`../observations/README.md`](../observations/README.md).
2. Read the vendor's docs for what a recording cannot show: token lifetimes,
   refresh rotation and its grace, rate limits and their headers, the
   expired-token response, scope quirks. Put each fact in `docs.json` with the
   URL it came from, and `unknown` where the docs are silent.
3. Write `crates/connect_vendor_mock/profiles/<app>.toml`, starting from the profile of an
   app with the same `client_registration`. Take every value from the two
   sources as the table above says, and comment anything a reader could not
   trace to them at a glance.
4. List in `sources` the observation files used and the doc URLs that back
   the values.
5. Run `cargo nextest run -p connect_vendor_mock`, which loads every profile.
   An unknown key or a missing required one is a parse error.
