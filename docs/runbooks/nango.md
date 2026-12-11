# Nango Cloud connectors

Setting up and running the Nango source of the connectors
(`crates/integrations/sources/source_nango`). Users connect an
app the Nango environment has an integration for, where the catalog has
Nango serve it, through Nango's own pre-approved OAuth apps
("Nango-managed" credentials). Nango keeps the grant; Macro keeps a row in
`nango_connections`. API calls go through Nango's proxy, MCP through a Nango
agent session pinned to the connection.

Nango is off until a process has `NANGO_SECRET_KEY`. Which apps Nango
serves is the catalog's `sources` row `nango` and its `integrations` rows
([connector catalog runbook](connector-catalog.md)), the same for every
user: a row's `source_app` is a Nango integration key. Nango's own
list only checks the rows: a row is offered only while the environment has
that integration. The list is the environment's integrations, read from
Nango (`GET /integrations`, each provider's `proxy.base_url` from
`GET /providers/{provider}`) and cached for a minute per process
(`sources/source_nango/src/apps.rs`). Each integration is named by a Macro app
id, for its name and icon (`native_apps.json`) and its pinned tools: its
provider's entry in `PROVIDER_APPS` (`sources/source_nango/src/models.rs`;
`google-mail` is `gmail`, `google-sheet` is `google_sheets`), else its name
with `-` as `_` (`microsoft-teams` is `microsoft_teams`), else the one
shipped Macro app id that is the same without `_` and `-`
(`MacroAppIds`, `outbound/src/hosted_apps.rs`). A provider that is not an app
id, or has no usable proxy base (none, not https, or one that depends on the
connection, like a subdomain), is skipped and logged. Each read (the
integrations, each provider) is cut off after 3 seconds
(`APPS_READ_TIMEOUT`), providers read together. If Nango can't be read in
time, it lists no apps for 15 seconds (`APPS_RETRY_AFTER`), then is asked
again (logged: `could not read a hosted source's apps` or `reading a
hosted source's apps timed out`, `what = nango.integrations`).

An integration has at most one serving row. The seed made the `nango`
source `deprecating` (it serves nothing new) and a `nango` row
`deprecating` wherever Connect served the app as a provider (Slack, for
example), so Connect keeps serving there until an operator moves the
integration.

Local stacks: `cargo x local` makes the `nango` source healthy after boot
when your `local/lcl_personal` has a `NANGO_SECRET_KEY`
([running locally](../development/running-locally.md)).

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
   `sources/source_nango/src/tools.json`: a pinned name Nango doesn't know makes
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
contacts, companies and deals). An app that falls short is turned off with
its row (below), with no code change.

## Turning it on

- Make the source healthy (`PUT .../sources/nango`, [catalog
  runbook](connector-catalog.md#per-environment-data-operations)), and move
  each integration Nango should serve
  (`POST .../integrations/<id>/move` to `nango`).
- Set `NANGO_SECRET_KEY` in both Doppler projects (`agent-harness-service`
  and `cloud-storage-service`) in the same change: with it in one only, the
  harness and the document storage service disagree on what Nango lists,
  so on which rows are offered.
- Which apps Nango serves is the rows', not Nango's: an integration with no
  healthy `nango` row is never offered, and one whose row is
  `deprecating` (Slack, where Connect serves it) leaves its users on
  Connect's row.
- Connections are tagged `macro_env` (`local`, `dev`, `prod`), so a local
  stack sharing Nango's `dev` environment with hosted dev never lists, or
  deletes, hosted dev's connections.

## Turning an app on or off

An app is served by Nango when both hold: the Nango environment has its
integration, and the catalog has a healthy (or degraded) `nango` row for it
whose `source_app` is that integration key. Read the row first: the seed
already wrote rows for the apps Nango served then
([catalog runbook](connector-catalog.md#calling-the-routes-dev)).

- On: create its integration in the Nango environment (above). Then, if its
  row is missing or not healthy, put it through the catalog admin route
  (`PUT .../integrations`, `"source": "nango"`, `"sourceApp"` the
  integration key, `"status": "healthy"`), or move the integration to it
  when another source serves it. The route refuses a key Nango doesn't list
  yet: wait out the minute Nango's list is cached. Add its pinned tools to `sources/source_nango/src/tools.json`
  and its metadata to `native_apps.json` for its name and icon.
- Off: put its row `deprecating` (connections keep working, nudged to
  reconnect through the serving row) or `deprecated` (they must
  reconnect), through the same route. New connections stop at once; nothing
  is deleted. Deleting the integration in Nango instead stops offering it
  within a minute, and its connections then provide nothing.
- Existing connections always resolve through their own `nango` row, whatever
  its status. One with no row at all (an integration created after the seed)
  is not counted and is logged as `catalog drift` until the row is added
  ([catalog runbook](connector-catalog.md#calling-the-routes-dev)).
- Several integrations for one provider: only the first by key is listed
  (logged), so a row naming another key is not offered.

## What to look at

| What | Where |
| --- | --- |
| Which apps Nango serves | Span `nango.apps` (`cached`, `read_failed`, `apps`), `nango.integrations` (`listed`) and `nango.provider`; logs: `skipping a Nango provider that is not an app id`, `skipping a Nango app whose provider has no usable API base`, `Nango has several integrations for one app; using the first by key`, and an unreadable list |
| Which rows serve | The catalog tables ([catalog runbook](connector-catalog.md)); drift logs `catalog drift: a held connection's source app has no integrations row` with `source=nango` |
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
