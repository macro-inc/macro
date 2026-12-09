# Nango Cloud connectors

Setting up and running the Nango source of the connectors
(`crates/integrations/connectors/outbound/src/nango`). Users on the
`connect-v2` and `nango` flags connect an allowlisted app (by default Slack,
HubSpot and Microsoft Teams) through Nango's own pre-approved OAuth apps
("Nango-managed" credentials). Nango keeps the grant; Macro keeps a row in
`nango_connections`. API calls go through Nango's proxy, MCP through a Nango
agent session pinned to the connection.

Nango is off until a process has `NANGO_SECRET_KEY`. With the key set it
acts for a user only when both PostHog flags are on for them: `connect-v2`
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

1. Create the integrations `slack`, `hubspot` and `microsoft-teams` with
   Nango-managed credentials, in the dashboard or with the API (the
   credential type can't be changed afterwards):

   ```sh
   curl -X POST https://api.nango.dev/integrations \
     -H "Authorization: Bearer $NANGO_SECRET_KEY" \
     -H 'Content-Type: application/json' \
     -d '{"unique_key":"slack","provider":"slack","credentials":{"type":"NANGO_MANAGED"}}'
   ```

2. Turn on each integration's catalog tools (its tools page in the
   dashboard). Check the names against
   `outbound/src/nango/tools.json`: a pinned name Nango doesn't know makes
   every session fall back to Nango's meta tools (the harness logs
   `pinned tools refused; degraded to meta tools`). Fix the file, not the
   environment.
3. Create an environment API key with the scopes
   `environment:connect_sessions:write`, `environment:connections:list`,
   `environment:connections:delete`, `environment:proxy` and
   `environment:agent_sessions:write`.
4. Put it in Doppler as `NANGO_SECRET_KEY`, configs `dev` and `prd` of both
   `agent-harness-service` and `cloud-storage-service` (document storage
   service). Local stacks: a developer's own `local/lcl_personal`, with the
   `dev` environment's key.

Before turning an app on in `prd`, connect it in `dev` and check the managed
app's scopes cover what Macro uses (Slack message search needs a user token;
Teams Graph scopes can need tenant admin consent; the HubSpot import reads
contacts, companies and deals). An app that falls short is dropped from
`NANGO_APPS` with no code change.

## Turning it on

- Turn the `nango` flag on for the users who should get Nango (above).
- Set `NANGO_SECRET_KEY` in both Doppler projects (`agent-harness-service`
  and `cloud-storage-service`) in the same change: with it in one only, the
  harness and the document storage service disagree on which source counts.
- With the defaults, Slack and HubSpot are `over_connector`. The moment the
  key is set and the `nango` flag is on, that user's existing connector
  Slack or HubSpot connection reads "not connected", and imports through it stop, until they connect the
  app again through Nango. Their connector rows stay. If that is not wanted
  yet, set `NANGO_APPS` with those apps `under_connector` first.
- Connections are tagged `macro_env` (`local`, `dev`, `prod`), so a local
  stack sharing Nango's `dev` environment with hosted dev never lists, or
  deletes, hosted dev's connections.

## The allowlist (`NANGO_APPS`)

Unset: the code's defaults (`nango::models::default_apps`). Set: a JSON
object replacing them; a malformed value stops the service at startup.

```json
{
  "slack": {"integration_key": "slack", "api_base": "https://slack.com/api", "precedence": "over_connector"},
  "hubspot": {"integration_key": "hubspot", "api_base": "https://api.hubapi.com", "precedence": "over_connector"},
  "microsoft_teams": {"integration_key": "microsoft-teams", "api_base": "https://graph.microsoft.com", "precedence": "under_connector"}
}
```

- `integration_key` is the Nango integration's unique key.
- `api_base` is the provider's `proxy.base_url` in Nango's `providers.yaml`
  (https only). An API call outside it is refused and never sent.
- `over_connector`: Nango counts for the app even where the connector
  serves it. `under_connector`: the connector counts where it serves the
  app, Nango only where it doesn't.

Box, YouTube, Intercom and QuickBooks (Nango provider `intuit`) are config
additions, plus their `tools.json` and `native_apps.json` entries.

## What to look at

| What | Where |
| --- | --- |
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
