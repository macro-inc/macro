# connect_connections

## What it is

Connections: the catalog API, connect sessions and their pages, vendor OAuth
and its callbacks, encrypted grants and their refresh, a customer's
connections and users, its own OAuth clients, and the connect funnel.

## Scope

- Owns: `domain` (`ConnectionsService`, `Repository`, `Customers`, `oauth`,
  `funnel`), `inbound`, `outbound::{cipher, oauth}`. `OAuthService` implements
  `connect_core`'s `Grants`, `SlackBots` and `Disconnects`.
- Not here: the gateway and API connectors → `connect_gateway`,
  `connect_api_connectors`; storage → `connect_store`.

## Boundaries

- Depends on `connect_core`, `connect_registry`, `connect_site`,
  `connect_client`; never on another context crate.

## Gotchas

- Frozen: the `grant refresh ok|failed|unavailable` log lines in
  `domain/oauth.rs`, which CloudWatch metric filters match.
- `test-support` shortens the refresh backoff and exposes the connect pages
  for the whole-app tests in `connect_server`; deploys never enable it.
