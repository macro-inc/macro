# connect_connections

## What it is

Connections: the catalog API, connect sessions and their pages, vendor OAuth
and its callbacks, encrypted grants and their refresh, a customer's
connections and users, its own OAuth clients, and the connect funnel.

## Scope

- Owns: `domain` (`ConnectionsService`, `catalog`, `funnel`, `oauth`),
  `inbound`, `outbound::{cipher, oauth}`. `OAuthService` is one struct; each
  use case is an `impl OAuthService` in `domain/oauth/<case>.rs`, re-exported
  from `domain/oauth.rs`. It implements `connect_core`'s `Grants`,
  `SlackBots` and `Disconnects` (`grants.rs`).
- Decisions live in the service: which connect page comes next
  (`flow.rs`), catalog filters, listing access, funnel windows. Handlers
  parse, call one service method and render (`inbound/connect/pages.rs`).
- Not here: the gateway and API connectors → `connect_gateway`,
  `connect_api_connectors`; storage → `connect_store`.

## Boundaries

- Depends on `connect_core`, `connect_registry`, `connect_site`,
  `connect_client`; never on another context crate.
- Not used: `upstream_error` (the wire answers vendor failure 502
  `oauth_failed`; spans record `vendor_failed`/`vendor_unavailable`), and
  trace headers to vendors (third parties never join our trace).

## Checks

- `cargo check -p connect_connections --no-default-features` builds the
  domain alone; the flow's tests are `connect_server`'s whole-app tests.

## Gotchas

- Frozen: routes, wire JSON, port traits and the models they name, and the
  `grant refresh ok|failed|unavailable` log lines in
  `domain/oauth/refresh.rs`, which CloudWatch metric filters match.
- `domain/oauth/contexts.rs` values seal stored grants; their test pins them.
- No doc comments on utoipa handlers or the funnel's `ToSchema` types: they
  would change `/openapi.json`.
- Spans built by hand (`authorize`, `callback`, `connect.setup.save`) are
  parented on the session's traceparent before they start (`domain/trace.rs`);
  `set_parent` on a started span fails. Spans record `connect_attempt`, never
  a token, state or user id.
- `test-support` shortens the refresh backoff and exposes the connect pages
  for the whole-app tests in `connect_server`; deploys never enable it.
