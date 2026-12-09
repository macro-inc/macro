# Nango Cloud connectors

Setting up and running the Nango source of the connectors
(`crates/integrations/connectors/outbound/src/nango`). Users on the
`connect-v2` and `nango` flags connect an app the Nango environment has an
integration for, through Nango's own pre-approved OAuth apps
("Nango-managed" credentials). Nango keeps the grant; Macro keeps a row in
`nango_connections`. API calls go through Nango's proxy, MCP through a Nango
agent session pinned to the connection.

Nango is off until a process has `NANGO_SECRET_KEY`. Its apps are not
configured in Macro: they are the providers of the environment's
integrations, read from Nango (`GET /integrations`, each provider's
`proxy.base_url` from `GET /providers/{provider}`) and cached for a minute
per process. Creating an integration in the Nango dashboard turns its app on;
deleting it turns the app off within a minute. The app id is Macro's id for
the provider: its entry in `PROVIDER_APPS` (`outbound/src/nango/models.rs`;
`google-mail` is `gmail`, `google-sheet` is `google_sheets`), else its name
with `-` as `_` (`microsoft-teams` is `microsoft_teams`), else the one
shipped Macro app id that is the same without `_` and `-`; Nango is still
called by the integration's key and the provider's name. A provider that is
not an app id, or has no usable proxy base (none, not https, or one that
depends on the connection, like a subdomain), is skipped and logged. Each
read (the integrations, each provider) is cut off after 3 seconds
(`APPS_READ_TIMEOUT`), providers read together. If Nango can't be read in
time, Nango serves no apps for 15 seconds (`APPS_RETRY_AFTER`), then is
asked again (logged: `could not read a hosted source's apps` or `reading a
hosted source's apps timed out`, `what = nango.integrations`).

No app is served by two sources: Nango follows the shared order
`SOURCE_PRECEDENCE` (`crates/integrations/connectors/core/src/catalog.rs`):
Macro's own (the GitHub link), then the connector service (Macro Connect),
then Nango, then Composio. An integration for an app the connector serves
(Slack, for example) is skipped and logged (`an app two sources serve:
keeping the higher one`, with the app and both sources). Nango has its own
flag, so Composio keeps an app Nango serves too (logged once per read);
per user, Nango counts for it when the user is on `nango`, Composio
otherwise.

With the key set, Nango acts for a user only when both PostHog flags are on for them: `connect-v2`
and `nango`. With either off, the flags unreadable (counted as off), or
without the connector configured (`CONNECTOR_CLIENT_ID`), Nango is not read
for that user: its apps are not in their catalog, connecting goes to the
connector (or is refused for an app only Nango serves), and their Nango rows
stay as they are, counting again when the flag comes back on.

## The `nango` flag

A boolean PostHog flag, key `nango`, read per user in
`crates/integrations/connectors/outbound/src/connect_v2_flag.rs` (the only
reader, one 60-second cache beside `connect-v2`); the web follows the
server. Missing or unreachable is off. Roll it out like `connect-v2`: first
to internal users by email or a cohort, then a percentage of users who
already have `connect-v2`. Turning it off for a user takes effect within a
minute and gives their apps back to the connector.

Local stacks: `NANGO_LOCAL_ROLLOUT=true` puts every user on it, PostHog
unread; the local connector run sets it beside `CONNECT_V2_LOCAL_ROLLOUT`
([running locally](../development/running-locally.md)). It is refused
outside local.

## One-time setup, per Nango environment

Nango has a `dev` and a `prod` environment; Macro's dev uses `dev`, prd uses
`prod`. Do each step in both.

1. Create an integration per app to serve (for example `hubspot` and
   `microsoft-teams`) with Nango-managed credentials, in the dashboard or with the API (the
   credential type can't be changed afterwards):

   ```sh
   curl -X POST https://api.nango.dev/integrations \
     -H "Authorization: Bearer $NANGO_SECRET_KEY" \
     -H 'Content-Type: application/json' \
     -d '{"unique_key":"hubspot","provider":"hubspot","credentials":{"type":"NANGO_MANAGED"}}'
   ```

2. Turn on each integration's catalog tools (its tools page in the
   dashboard). Check the names against
   `outbound/src/nango/tools.json`: a pinned name Nango doesn't know makes
   every session fall back to Nango's meta tools (the harness logs
   `pinned tools refused; degraded to meta tools`). Fix the file, not the
   environment.
3. Create an environment API key with the scopes
   `environment:connect_sessions:write`, `environment:connections:list`,
   `environment:connections:delete`, `environment:proxy`,
   `environment:agent_sessions:write` and `environment:integrations:list`,
   plus read access to providers (`GET /providers/{provider}`).
4. Put it in Doppler as `NANGO_SECRET_KEY`, configs `dev` and `prd` of both
   `agent-harness-service` and `cloud-storage-service` (document storage
   service). Local stacks: a developer's own `local/lcl_personal`, with the
   `dev` environment's key.

Before turning an app on in `prd`, connect it in `dev` and check the managed
app's scopes cover what Macro uses (Slack message search needs a user token;
Teams Graph scopes can need tenant admin consent; the HubSpot import reads
contacts, companies and deals). An app that falls short is turned off by
deleting its integration, with no code change.

## Turning it on

- Turn the `nango` flag on for the users who should get Nango (above).
- Set `NANGO_SECRET_KEY` in both Doppler projects (`agent-harness-service`
  and `cloud-storage-service`) in the same change: with it in one only, the
  harness and the document storage service disagree on which source counts.
- An app the connector serves stays the connector's even with an
  integration for it in Nango: the integration is skipped. Existing Nango
  rows for such an app stay stored and count again if the connector stops
  serving it.
- Connections are tagged `macro_env` (`local`, `dev`, `prod`), so a local
  stack sharing Nango's `dev` environment with hosted dev never lists, or
  deletes, hosted dev's connections.

## Turning an app on or off

- On: create its integration in the Nango environment (above). Within a
  minute it lists for users on the flags, unless the connector serves it.
  Add its pinned tools to `outbound/src/nango/tools.json` and its metadata
  to `native_apps.json` for its name and icon.
- Off: delete the integration. Within a minute the app stops counting;
  existing connections stay stored and count again if it comes back.
- Several integrations for one provider: the first by key is used (logged).

## What to look at

| What | Where |
| --- | --- |
| Which apps Nango serves | Span `nango.apps` (`cached`, `read_failed`, `apps`), `nango.integrations` (`listed`) and `nango.provider`; logs for skipped duplicates, unusable providers and an unreadable list |
| Connect, list, delete, sessions, proxy | Spans `nango.connect_session`, `nango.list_connections`, `nango.delete_connection`, `nango.agent_session`, `nango.proxy`, by `app` / `integration` and `status` |
| Sessions degraded to meta tools | Logs: `pinned tools refused; degraded to meta tools` |
| Agent sessions dropped after a failure | Logs: `a Nango agent session failed to open; dropped it` (5xx, transport), `Nango refused a cached agent session; minting another` (401/403), or, for a sandbox call through the egress proxy, `a call through a cached upstream failed; telling its source`; the next request mints a fresh session |
| Grants Nango can no longer refresh | `nango.proxy` errors with `NeedsReauth`; Nango answers 424 `connection_refresh_backoff` |
| Rate limits | Nango answers 429 with `Retry-After` (200/min on Free, 1,000/min on pay-as-you-go, account-wide); callers pace on it. A connect polls `complete` (one `GET /connections`) every 2 s for up to 10 minutes while its page is open |

A connection always lists as connected: Macro learns that Nango can no
longer refresh a grant only when a call through it is refused (no auth
webhook yet), so the UI offers no reconnect until then.

## Billing hygiene

Nango bills per connection per month. Completing a connect deletes every
other connection Nango lists for that user and app, and the one the row held
before; removing a connection or closing an account deletes it at Nango
first. A user deleted outright cascades the row away but leaves the Nango
connection: there is no orphan sweep yet.
