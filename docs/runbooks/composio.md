# Composio connectors

Setting up and running the Composio source of the connectors
(`crates/integrations/connectors/outbound/src/composio`). Users on the
`connect-v2` and `composio` flags connect an app through one of the Composio
project's auth configs (Composio-managed OAuth apps). Composio keeps the
grant; Macro keeps a row in `composio_connections`. API calls go through
Composio's proxy, MCP through a Composio tool router session pinned to the
connected account and its toolkit. The code is typed HTTP against Composio's
v3 API (`/api/v3.1`, `x-api-key`); there is no Rust SDK.

Composio is off until a process has `COMPOSIO_API_KEY`. Its apps are not
configured in Macro: they are the toolkits of the project's enabled auth
configs, read from Composio (`GET /api/v3.1/auth_configs`) and cached for a
minute per process. Creating an auth config in the Composio dashboard turns
its app on; deleting or disabling it turns the app off within a minute. The
read is cut off after 3 seconds (`APPS_READ_TIMEOUT`); if Composio can't be
read in time, Composio serves no apps for 15 seconds (`APPS_RETRY_AFTER`),
then is asked again (logged: `could not read a hosted source's apps` or
`reading a hosted source's apps timed out`, `what =
composio.auth_configs`).

With the key set, Composio acts for a user only when both PostHog flags are
on for them: `connect-v2` and `composio`. With either off, the flags
unreadable (counted as off), or without the connector configured
(`CONNECTOR_CLIENT_ID`), Composio is not read for that user: its apps are
not in their catalog, connecting goes to the connector (or is refused for an
app only Composio serves), and their Composio rows stay as they are,
counting again when the flag comes back on. Nango keeps its own flag,
`nango`; either can be on without the other.

## Which source counts: one source per app

No app is served by two sources. The order is `SOURCE_PRECEDENCE` in
`crates/integrations/connectors/core/src/catalog.rs`, the one place the rule
lives; Nango follows it too ([Nango runbook](nango.md)):

1. Macro's own (the GitHub link; Gmail, Calendar and Outlook sync outside
   the connectors);
2. the connector service (Macro Connect);
3. Nango;
4. Composio.

An auth config for an app a flag-independent source above Composio serves
(Macro's own, the connector) is skipped when Composio's apps are read, and
logged (`an app two sources serve: keeping the higher one`, with the app and
both sources). Nango has its own flag, so an app Nango serves too stays in
Composio's list (logged once per read: `Nango serves these Composio apps
too`): the rules (`resolve::counted_source`) pick per user, Nango for a user
on `nango`, Composio for a user on `composio` alone. The rules apply the
whole order per user, so a duplicate the read could not see (the
connector's catalog unreadable then) still never counts. Tests:
`outbound/src/composio/apps/test.rs`, `core/src/resolve/test/composio.rs`
and `outbound/src/fake/service_test/composio.rs`.

## The `composio` flag

A boolean PostHog flag, key `composio`, read per user in
`crates/integrations/connectors/outbound/src/connect_v2_flag.rs` (the only
reader, one 60-second cache beside `connect-v2` and `nango`); the web
follows the server. Missing or unreachable is off. It does nothing without
`connect-v2`. Roll it out like `nango`: first to internal users by email or a
cohort, then a percentage of users who already have `connect-v2`. Turning it
off for a user takes effect within a minute and gives their apps back to the
connector (or Nango).

Create the flag in PostHog (boolean, off) before rolling out, if it is not
there yet: a missing flag reads as off for everyone.

Local stacks: `COMPOSIO_LOCAL_ROLLOUT=true` puts every user on it, PostHog
unread; the local connector run sets it beside `CONNECT_V2_LOCAL_ROLLOUT`.
It is refused outside local. Composio still needs a developer's
`COMPOSIO_API_KEY` to come on.

## Doppler keys

| Key | What | Where |
| --- | --- | --- |
| `COMPOSIO_API_KEY` | The Composio project's API key (secret) | `dev` and `prd` of `agent-harness-service` and `cloud-storage-service`; a developer's own `local/lcl_personal` |

There is no app config: the apps are the project's auth configs. The key is
not in Doppler yet: it is added after Eric's OK. Set it in both projects in
the same change: with it in one only, the harness and the document storage
service disagree on which source counts. Local stacks have no placeholder
(`xtask_local` leaves it unset, as it does Nango's key), so Composio stays
off locally unless a developer sets it.

`OVERRIDE_COMPOSIO_API_URL` (process environment, never Doppler) points a
process at a Composio mock; the default is `https://backend.composio.dev`
(`service_urls::ComposioApiUrl`).

## Turning an app on or off

Use one Composio project for dev and one for prd. Local stacks may share
dev's: connected accounts are made for the Composio user id
`<env>:<macro user id>` (`local`, `dev`, `prod`), so a local stack never
lists, or deletes, hosted dev's accounts.

- On: create an auth config on the app's toolkit with Composio-managed auth
  (dashboard, Auth Configs), enabled. The app is Macro's id for the toolkit:
  its entry in `TOOLKIT_APPS` (`outbound/src/composio/models.rs`), else the
  slug when Macro knows it, else the one shipped Macro app id that is the
  same without `_` and `-` (`googledrive` is `google_drive`), else the slug
  itself, as an app Macro ships no name or icon for (add one to
  `TOOLKIT_APPS` if it should be an existing app). A slug that can't be an
  app id is skipped and logged. Composio is still called by the toolkit's
  own slug. Within a minute it lists for users on the flags, unless the
  connector serves it.
- Off: delete or disable the auth config. Within a minute the app stops
  counting; existing connections stay stored and count again if it comes
  back.
- Several enabled auth configs for one toolkit: the first by id is used
  (logged).

Before turning an app on in `prd`, connect it in `dev` and check the managed
app's scopes cover what Macro uses.

## How a connection works

- Connect: `POST /api/v3.1/connected_accounts/link` for the user's Composio
  id and the app's auth config; the app opens the returned page in a tab
  (`ConnectStep::OpenUrl`, no web change) and polls `complete`. The account
  Composio made for the link (`connected_account_id` in its answer) is kept
  in Redis for an hour as the user's latest link for the app
  (`connectors:composio_link:*`); `complete` lists the user's `ACTIVE`
  accounts under that auth config and keeps only that one (or, if Composio
  named none, the newest made since the link was asked for). An older active
  account never completes the connect; with no link started, `complete` is
  not found. Nothing the browser reports is trusted.
- Status: a stored account's grant follows its Composio status, read once a
  minute per user (`GET /api/v3.1/connected_accounts?user_ids=...`, every
  page up to 20 of 100): `ACTIVE`
  (or still connecting) is connected; `FAILED`, `EXPIRED`, `INACTIVE`,
  `REVOKED` or gone is needs-reauth. If Composio can't be read, connections
  list as connected.
- API: `POST /api/v3.1/tools/execute/proxy` with the full URL (https, no
  credentials), its query and headers as `parameters`; Composio refuses a
  host other than the toolkit's own. An answer over 16 MiB
  (`API_BODY_LIMIT`, shared with Nango) is an error, read no further.
  Composio's own 4xx is needs-reauth when
  the account is no longer `ACTIVE`; its 5xx or 429 is an error. File
  downloads are not offered.
- MCP: `POST /api/v3.1/tool_router/session` limited to the toolkit and the
  one account, with search, workbench, multi-execute and connection
  management off and the toolkit's tools preloaded. The session's MCP URL
  takes the API key as `x-api-key`, sent only when the URL is https on
  `composio.dev` (or a subdomain) or on the configured API host; the egress
  proxy stamps it server-side.
  Sessions are cached per process, dropped when a dial or egress call fails.
- Disconnect: deletes the account at Composio
  (`DELETE /api/v3.1/connected_accounts/{id}`), ends its cached session,
  then deletes the row. Closing an account keeps the row if Composio won't
  delete.

## What to look at

| What | Where |
| --- | --- |
| Which apps Composio serves | Span `composio.apps` (`cached`, `read_failed`, `apps`) and `composio.auth_configs` (`pages`, `enabled`); logs for skipped duplicates and an unreadable list |
| Connect, list, statuses, delete, sessions, proxy | Spans `composio.connect_link`, `composio.list_accounts`, `composio.account_statuses`, `composio.delete_account`, `composio.tool_session`, `composio.proxy`, by `app` / `toolkit` and `status` |
| A user's connections | Span `composio.connections`: `rows`, `statuses_read` |
| Sessions dropped after a failure | Logs: `a Composio tool router session failed to open; dropped it`, `Composio refused a cached tool router session; minting another` |
| Composio unreadable while listing | Logs: `could not read Composio account statuses; counting them as working` |
| Grants that need reauth | `composio.proxy` errors with `NeedsReauth`; the connection lists as needing reauth within a minute |

## Billing hygiene

Completing a connect deletes every other active account Composio lists for
that user and auth config, and the one the row held before; removing a
connection or closing an account deletes it at Composio first. A user
deleted outright cascades the row away but leaves the Composio account:
there is no orphan sweep yet. Abandoned connect links expire at Composio on
their own.
