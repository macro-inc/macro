# Composio connectors

Setting up and running the Composio source of the connectors
(`crates/integrations/sources/source_composio`). Users connect an
app the catalog has Composio serve through one of the Composio project's
auth configs (Composio-managed OAuth apps). Composio keeps the
grant; Macro keeps a row in `composio_connections`. API calls go through
Composio's proxy, MCP through a Composio tool router session pinned to the
connected account and its toolkit. The code is typed HTTP against Composio's
v3 API (`/api/v3.1`, `x-api-key`); there is no Rust SDK.

Composio is off until a process has `COMPOSIO_API_KEY`. Which apps Composio
serves is the catalog's `sources` row `composio` and its `integrations`
rows ([connector catalog runbook](connector-catalog.md)), the same for
every user: a row's `source_app` is a Composio toolkit slug.
Composio's own list only checks the rows: a row is offered only while the
project has an enabled auth config on that toolkit. The list is the
toolkits of the project's enabled auth configs, read from Composio
(`GET /api/v3.1/auth_configs`) and cached for a minute per process
(`sources/source_composio/src/apps.rs`). The read is cut off after 3 seconds
(`APPS_READ_TIMEOUT`); if Composio can't be read in time, it lists no apps
for 15 seconds (`APPS_RETRY_AFTER`), then is asked again (logged: `could
not read a hosted source's apps` or `reading a hosted source's apps timed
out`, `what = composio.auth_configs`).

## Which row serves

An integration has at most one serving row
([catalog runbook](connector-catalog.md#what-the-tables-mean)). The seed
made the `composio` source `deprecating` (it serves nothing new) and a
`composio` row `deprecating` wherever Connect served the app as a provider,
so Connect keeps serving there until an operator moves the integration.
`catalog_serve_connect_native_composio` then turned the source `healthy`,
`catalog_composio_serves_only_slack` left Composio serving Slack only,
`catalog_composio_serves_meta_ads` added Meta Ads and
`catalog_composio_slack_is_slackbot` put Slack on the `slackbot` toolkit
([catalog runbook](connector-catalog.md#what-serves-now)).

Slack is Composio's `slackbot` toolkit (`TOOLKIT_APPS` names it `slack`),
not its `slack` toolkit, whose auth config is disabled in dev and prd. A
Slack connection is a bot in the user's workspace: its tools read and post
as that bot, see only the channels it is added to, and can't act as the user
(no user-token tools such as searching all messages or reading the user's
DMs). A connection made under the `slack` toolkit belongs to that disabled
auth config: it still counts for Slack but provides nothing and reads as
needing reconnection, and Reconnect makes a `slackbot` connection. Keep only
one of the two toolkits enabled: both name the app `slack`, and the first by
slug (`slack`) would win.
Another app: `POST .../integrations/<id>/move` to `composio`
([catalog runbook](connector-catalog.md#per-environment-data-operations)).
GitHub is Macro's own row. Tests: `core/src/serving/test.rs`,
`integration_catalog/src/fake/service_test.rs` and
`sources/source_composio/src/apps/test.rs`.

Local stacks: `cargo x local` makes the `composio` source healthy after
boot when your `local/lcl_personal` has a `COMPOSIO_API_KEY`
([running locally](../development/running-locally.md)).

## Doppler keys

| Key | What | Where |
| --- | --- | --- |
| `COMPOSIO_API_KEY` | The Composio project's API key (secret) | `dev` and `prd` of `agent-harness-service` and `cloud-storage-service`; a developer's own `local/lcl_personal` |

There is no app config: the rows say which apps Composio serves, the
project's auth configs where it can. The key is
not in Doppler yet: it is added after Eric's OK. Set it in both projects in
the same change: with it in one only, the harness and the document storage
service disagree on what Composio lists, so on which rows are offered. Local stacks have no placeholder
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

An app is served by Composio when both hold: the project has an enabled
auth config on its toolkit, and the catalog has a healthy (or degraded)
`composio` row for it whose `source_app` is that toolkit slug. Read the row
first: the seed already wrote rows for the toolkits Composio served then
([catalog runbook](connector-catalog.md#calling-the-routes-dev)).

- On: create an auth config on the app's toolkit with Composio-managed auth
  (dashboard, Auth Configs), enabled. Then, if its row is missing or not
  healthy, put it through the catalog admin route (`PUT .../integrations`,
  `"source": "composio"`, `"sourceApp"` the toolkit slug, `"status":
  "healthy"`), or move the integration to it when another source serves it; the integration is Macro's app id
  (`googledrive` is `google_drive`, `TOOLKIT_APPS` in
  `sources/source_composio/src/models.rs`). The route refuses a toolkit Composio
  doesn't list yet: wait out the minute Composio's list is cached. Composio
  is still called by the toolkit's own slug. Composio's list names each
  toolkit by a Macro app id only for its name and icon: its entry in
  `TOOLKIT_APPS`, else the slug when Macro knows it, else the one shipped
  Macro app id that is the same without `_` and `-` (`MacroAppIds`,
  `outbound/src/hosted_apps.rs`), else the slug itself (add a
  `TOOLKIT_APPS` entry if it should be an existing app). A slug that can't
  be an app id is skipped and logged. Its icon is the app's own: the
  `icon_url` Macro ships for that app id (`native_apps.json`), else the
  toolkit's logo from Composio (for some toolkits a wordmark tile Composio
  draws, as for Meta Ads), else a monogram.
- Off: put its row `deprecating` (connections keep working, nudged to
  reconnect through the serving row) or `deprecated` (they must reconnect),
  through the same route. New connections stop at once; nothing is deleted.
  Deleting or disabling the auth config instead stops offering it within a
  minute, and its connections then provide nothing. To bring them back,
  enable that same auth config again (connections are bound to it; a new
  config for the toolkit doesn't restore them).
- Existing connections always resolve through their own `composio` row,
  whatever its status. One with no row at all (a toolkit enabled after the
  seed) is not counted and is logged as `catalog drift` until the row is
  added ([catalog runbook](connector-catalog.md#calling-the-routes-dev)).
- Several enabled auth configs for one toolkit: the first by id is used
  (logged). Two toolkits naming one app: only the first is listed (logged).

Before turning an app on in `prd`, connect it in `dev` and check the managed
app's scopes cover what Macro uses.

## How a connection works

- Connect: `POST /api/v3.1/connected_accounts/link` for the user's Composio
  id and the app's auth config (a serving row whose toolkit has no enabled
  auth config is refused as misconfigured, 502 `connectMisconfigured`, and
  logged with the toolkit); the app opens the returned page in a tab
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
| Which apps Composio serves | Span `composio.apps` (`cached`, `read_failed`, `apps`) and `composio.auth_configs` (`pages`, `enabled`); logs: `skipping a Composio toolkit that is not an app id`, `Composio has several enabled auth configs for one toolkit; using the first by id`, `two Composio toolkits name one app; using the first`, and an unreadable list |
| Which rows serve | The catalog tables ([catalog runbook](connector-catalog.md)); drift logs `catalog drift: a held connection's source app has no integrations row` with `source=composio` |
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
