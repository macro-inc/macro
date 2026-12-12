# Connector catalog

Which source serves each connector integration, how each is doing, and
what users call it, is three MacroDB tables Macro owns: `sources`,
`integration_sources` and `integration_apps`. They are the same for every
user: no rollout flag decides serving. Operators change them only through
the internal catalog routes below, which check every change and record it in
`integration_catalog_history`. Code:
`crates/integrations/integrations/core/src/{serving,catalog_admin}.rs`,
`inbound/src/catalog_admin.rs`, `crates/integrations/integration_catalog/src/store.rs`; migrations
`20261210231201_create_integration_catalog.sql`,
`20261211225537_catalog_split_integration_apps` and
`20261212003338_catalog_drop_products`.

`integration_sources` was named `integrations` until the split; the view
`integrations` (every column of `integration_sources`) keeps code released
before it working, and goes once no running code reads it. `integration_apps`
becomes `integrations` then. Read and write the tables, never the view.

## What the tables mean

- **Integration** (`integration_sources.integration_id`,
  `integration_apps.id`): Macro's own id for an app (`linear`, `google`),
  stable forever. Users and importers only ever name integrations.
- **App** (`integration_apps`): one row per integration a user connects:
  its `name`, `description` and `icon_url` (over its source's icon, where
  set). Browsing shows them over the source's own display data, and catalog
  search matches the name and the start of any word of the description
  (`search` is a `simple` tsvector of both, GIN-indexed, for SQL). Connect's
  Google is "Google Drive, Docs & Sheets", its Microsoft "Microsoft
  OneDrive, Excel & SharePoint", each described by everything its grant
  reaches. Every row's integration has an app (a foreign key).
- **Source** (`sources.id`): who runs sign-in, holds the vendor's token and
  serves calls: `native` (Macro's own apps: the GitHub account link and the
  built-in directory of vendors' MCP servers, `mcp_overlays`, dialed with
  Macro's OAuth client), `custom` (servers users add by URL, which need no
  row), `macro_connect` (Macro Connect), `nango`, `composio` and
  `pipedream`.
- **Row** (`integration_sources`): one per integration × source. `source_app` is
  the source's own id for the app (a Connect provider, a Nango integration key, a Composio
  toolkit, a Pipedream slug, a vendor server's slug). `endpoints` renames
  Macro's endpoint names (`api`, `mcp`, a named server) to the source's,
  where they differ. A row is offered only where its source currently lists
  `source_app`, so the tables hold the superset of every environment.
- **No products**: an integration is one thing a user connects, with one
  grant; a provider's several MCP servers (Google's Drive, Docs, Sheets) are
  endpoints of its one row. The legacy product ids (`google_drive`,
  `microsoft_excel`, ...) have no row and no app, and every reader of an id
  from outside the catalog reads one as its integration
  (`integrations_core::models::LEGACY_PRODUCTS`). `part_of` is kept as a
  column for code from before the split and must be NULL.
- **Serving row**: a row in `healthy` or `degraded`, on a source that is
  `healthy` or `degraded`. New connections go there. An integration has at
  most one row in `healthy` or `degraded` (`integration_sources_one_serving`, and
  the write path). Rows are never deleted (but the products', below).
- **A source this process has no handler for** (no credentials, such as
  `nango` without `NANGO_SECRET_KEY`): its `sources` row and its rows are
  left out of that process's catalog, and logged once (warn, "registers no
  handler for"); the read and the routes still answer.

An existing connection always resolves through its own source's row,
whatever that row's status: changing the catalog never makes a connection
disappear. The catalog decides only where new connections go. A connection
whose source app has no row is not counted and is logged (`catalog drift`);
the seed gave every connection held when it ran a row, so that log is a bug
signal: add the row (below).

## Statuses and what users see

A source's status applies to every row on it. A connection's state comes
from the pair (its row's status, its source's status): a degraded source
under a deprecating row shows both the outage and the nudge.

| Status | New connections | Existing connections show |
| --- | --- | --- |
| `healthy` | go here | active |
| `degraded` | go here, with the outage message | an outage notice: calls may fail; the connection is untouched |
| `deprecating` | never | still works, with a nudge to reconnect through the serving row |
| `deprecated` | never | must reconnect |

A row `healthy` on a `deprecating` source serves nothing until the source is
turned on: that is how Nango and Composio start. An integration with no
serving row is left out of the catalog (search and inspect), except for a
user who holds a connection to it, who sees it unavailable; their
connection keeps its state in their connections list. `user_copy` (on the row or the
source) is what users are told; the web has defaults. It must never name a
source.

## Scenarios

| Scenario | What you change | What users see |
| --- | --- | --- |
| A source is down | `PUT .../sources/<source>` `degraded` | an outage on every connection there; connections intact |
| One integration is down (Linear) | Linear's serving row → `degraded` (`PUT .../integrations`) | an outage on Linear connections |
| Use another source while one is down | `POST .../integrations/linear/move` | a nudge to reconnect; new connections go to the new row |
| Force users off a source | its rows (or the source) → `deprecated` | must reconnect |
| Move an integration for good | `POST .../move`: old serving row → `deprecating`, new row `healthy`, one change | new connections go to the new source; old ones are nudged |

`deprecating` keeps working and nudges; say in `user_copy` if it will stop.
Going to `deprecated` is always a separate, deliberate change.

## The seed (the cutover)

`create_integration_catalog` seeds the target state, the same in every
environment; deploying it is the cutover for everyone. Its header lists the
rules; in short:

- Sources: `native`, `custom`, `macro_connect` healthy; `nango`, `composio`
  deprecating (they serve nothing until turned on); `pipedream` degraded with
  outage copy, and every Pipedream row `deprecated` (its connections list as
  must-reconnect; nothing calls Pipedream). `catalog_retire_pipedream` then
  retires `pipedream` (source `deprecated`, no copy) and folds its old
  spellings of apps served today onto their integration (`confluence` is
  `confluence-mcp`).
- Rows: GitHub and every vendor MCP server (`mcp_overlays`) on `native`;
  none on `custom`; every Connect provider at the pinned registry revision,
  folded onto Macro's ids (`coda-mcp` is `coda`, Connect's API-only `notion` is
  `notion_api`), with its products; Nango's and Composio's known apps; every
  Pipedream app; and a row for every (integration, source) a connection held.
- Serving, once per integration: GitHub, then Connect's providers enabled in
  prod at the pinned revision (and their products), then the vendor server,
  then Nango, then Composio.
- Agents pinned to a re-keyed Connect id (`coda-mcp`) were re-pinned to the
  integration (`coda`). Session snapshots kept the old id.

The literal lists are generated by
`crates/integrations/integration_catalog/tooling/catalog_seed.py` from the
repo (`mcp_overlays` migrations, `native_apps.json`, `pipedream_apps.json`,
Nango's `tools.json` and keys, Composio's toolkits) and Connect's registry at
`CONNECT_REV`, read from git objects (`git -C ~/connect fetch origin` first;
origin is Forgejo). It fails on two serving integrations with one display
name. `macro_db_migrator`'s `integration_catalog` tests check the backfill,
the rules and Connect's prod set (`integration_catalog_connect_prod.txt`,
written by the generator); `integration_catalog/src/store/test.rs` checks the
repo's lists against the rows.

## What serves now

`catalog_serve_connect_native_composio` (after the seed) narrowed serving,
in every environment, to Macro Connect's serving rows (untouched), GitHub on
`native`, and Composio's list (Google Calendar, Docs, Drive, Meet, Sheets,
Slack) where Connect does not serve the app: Google Calendar, Google Meet
and Slack. It turned the `composio` source `healthy` and added a `composio`
row for each listed app that had none. Every other serving row went
`deprecating`: the built-in directory of vendor servers (every `native` row
but GitHub's), Nango's and Pipedream's. Their connections keep working
(nudged to reconnect where another row serves); no row was deleted. The
Gmail/Google Calendar sign-in and IMAP mail connections are linked outside
this catalog and have no rows. An integration nothing serves is no longer
listed, but to users who hold a connection to it (rule above). Its down migration restores the rows and source it
changed, unless an operator changed them since. Then
`catalog_composio_serves_only_slack` stopped Composio's Google Calendar and
Google Meet rows (`deprecating`): Google is Connect's Google app and Macro's
own sign-in. Then `catalog_composio_serves_meta_ads` added a healthy
`composio` row for Meta Ads (`meta_ads`, toolkit `metaads`), and
`catalog_composio_slack_is_slackbot` moved the Composio Slack row to the
`slackbot` toolkit. What serves:
Connect's apps, GitHub on `native`, Slack and Meta Ads on `composio`. Tests:
`macro_db_migrator`'s
`the_catalog_serves_only_connect_github_and_composios_list`,
`composio_then_serves_only_slack`, `composio_then_serves_meta_ads` and
`composio_slack_then_names_slackbot`.

## The split into apps and their sources

`catalog_split_integration_apps` renamed `integrations` to
`integration_sources` (its indexes and constraints too, `part_of` kept) with
the view `integrations` over it, and created `integration_apps`, seeded with
one row per integration but Connect's products (any integration with a row
`part_of` another): named from Connect's registry, else the vendor server's
or Pipedream's metadata, else its id in words; described from the vendor
server's or Pipedream's metadata. The names and descriptions are written by
`catalog_seed.py --apps`. Every seeded app is in the history (kind `app`, no
source). The product rows of other sources (Composio's `google_docs`,
`google_drive`, `google_sheets`; Pipedream's `google_*` and `microsoft_*`)
were left as they were (until `catalog_drop_products`). No foreign key tied `integration_sources` to
`integration_apps` then. Its down migration drops `integration_apps` and its
history and renames everything back. Test: `macro_db_migrator`'s
`the_catalog_splits_into_integrations_and_their_sources`, which also runs the
statements code from before the split runs against the view.

## Connections keyed by integration

`connection_stores_keyed_by_integration` gave every per-source connection
store an `integration_id` referencing `integration_apps.id`, so no
connection can name a product: `connector_connections` and
`connector_grants` (from the `macro_connect` row whose `source_app` is the
provider), `composio_connections` and `nango_connections` (the `app_slug`
if it is an app, else the source's row for it: older Composio code stored
toolkit slugs), `pipedream_mcp_connections` (the `pipedream` row for the
slug, else the slug), `github_links` (always `github`), and
`mcp_overlays.app_slug` for the built-in vendor servers. Servers users add
by URL have no integration. The column is nullable and a trigger
(`set_connection_integration_id`) fills it from the store's own key when a
writer leaves it out, so code from before it writes unchanged; a connection
to a product, or a key no catalog row names, was NULL until
`catalog_drop_products` named it (below) and made the column `NOT NULL`. A `PUT
.../integrations` row for an integration with no app adds its
`integration_apps` row (named from its source, else its id; kind `app` in
the history), so new connections to it can be stored. Test:
`macro_db_migrator`'s `connection_stores_are_keyed_by_integration`.

## Microsoft not offered

`catalog_macro_connect_microsoft_not_offered` stopped Macro Connect's
`microsoft` row and its products' rows (`part_of` it), in every
environment: they went `deprecating` (Connect's Entra app is not
publisher-verified yet, so most outside work users can't consent; Connect
switched the provider off too). Nothing else serves them, so Microsoft
leaves the catalog; a user holding a connection sees it unavailable, and the
connection keeps its state. Pipedream's `microsoft_*` rows and the native
Outlook mail link are untouched. Its down migration serves the rows again
if still as it left them. Test: `macro_db_migrator`'s
`macro_connect_microsoft_is_then_not_offered`.

## No products

`catalog_drop_products` deleted every row of a legacy product id on every
source (Connect's products, Composio's Google Docs, Drive and Sheets,
Pipedream's `google_*` and `microsoft_*`), each recorded in the history
(`after` NULL), and added `CHECK (part_of IS NULL)` and the foreign key
from `integration_sources.integration_id` to `integration_apps`. What each
deleted row's source app and product id were the integration of is kept in
`legacy_product_source_apps`; the stores' trigger
(`connection_integration_id`) falls back to it, so a connection stored
under a product's key (Pipedream's, Composio's) names the product's
integration. A connection whose key nothing names got an app of its own
(named by its key, set_by `migration:catalog_drop_products`). Every store's
`integration_id` is then `NOT NULL`. A connection none of whose source apps
has a row counts for the integration its store records, as must-reconnect
(`resolve::identify`), never dialed. The down migration restores the rows
from the history and the keys as `connection_stores_keyed_by_integration`
left them. Test: `macro_db_migrator`'s `the_catalog_drops_its_products`.

## Per-environment data operations

Each is a write-path change (curl examples below), never a flag or SQL.

- **Dev, after deploy.** A Connect provider enabled in dev but not prod
  (`enabled = { dev = true, prod = false }`; none at the pinned revision;
  Slack is off in both) serves in dev only after a move:
  `POST .../integrations/<id>/move` with `"source": "macro_connect"`,
  `"sourceApp": "<provider>"`.
- **Turning Nango or Composio on.** `PUT .../sources/nango` `healthy`. Its
  `healthy` rows then serve (Nango has none since
  `catalog_serve_connect_native_composio`; Composio is on). For an app another source serves, also
  `POST .../integrations/<id>/move` to `nango`. Turning it off again:
  `PUT .../sources/nango` `deprecating` (its connections keep working).
- **A local stack.** `cargo x local` bootstraps the catalog after boot
  through the same routes: it moves `fake-mcp` onto `macro_connect` when the
  local connector runs, and turns Nango and Composio on when their keys are
  present.
- **Retiring a source.** A source `deprecated` as a whole is retired: its
  connections are listed, counted and offered nowhere, and
  `GET /connectors/previous` lists the apps users held there (an endpoint as
  its parent integration), for the Integrations card to reconnect. Pipedream
  is retired; its rows stay `deprecated` until the code that reads its
  connections is gone; then delete the source with its code.

## What the write path refuses

- A row whose source this process does not register (422), or a serving row
  whose source does not list `source_app` (422). A row that no longer serves
  may name an app its source dropped.
- A change that gives an integration a different serving row that doesn't
  provide every endpoint the one it had provided (409): moving an
  integration whose imports read its API to a vendor MCP server that has
  none is refused.
- A row of, a move of, or a name for a legacy product id (409, "is part
  of"): name its integration.
- Tables that break the rules (409): two serving rows of one integration,
  two integrations on one source app.
- A move to where the integration already serves (400).
- An app with no `name`, or an `iconUrl` that is not `https:` or
  `data:image/` (400).
- A change raced by another (409, "the catalog changed while this change
  was checked"): writes take one lock, and a change is written only if the
  tables still equal the ones it was checked against. Nothing was written;
  send it again (re-read the rows first for a `PUT`).
- A change with no `setBy` or `reason` (400).

## Calling the routes (dev)

Internal callers only, on the agent harness (`DocumentCognitionServiceUrl`,
`https://dev-gateway.macro.com/cognition` on dev), with the
`x-internal-auth-key` header: the `INTERNAL_API_KEY` of the environment's
Doppler config. Never point these at prod without the change agreed first.

```sh
base=https://dev-gateway.macro.com/cognition/internal/connectors/catalog
key=(-H "x-internal-auth-key: $INTERNAL_API_KEY" -H 'content-type: application/json')

# The tables: sources, integrations (integration_sources rows) and apps.
curl -sS "${key[@]}" "$base" | jq '.integrations[] | select(.integration == "linear")'
curl -sS "${key[@]}" "$base" | jq '.apps[] | select(.integration == "linear")'

# What users call an integration (replaces name, description and icon).
curl -sS -X PUT "${key[@]}" "$base/apps/linear" -d '{
  "name": "Linear", "description": "Issues, projects and cycles.",
  "setBy": "<you>", "reason": "<why>"}'

# A source is down, or turned on.
curl -sS -X PUT "${key[@]}" "$base/sources/nango" -d '{
  "status": "healthy", "setBy": "<you>", "reason": "<why>"}'

# One integration is down, or back (rows are applied in order).
curl -sS -X PUT "${key[@]}" "$base/integrations" -d '{
  "rows": [{"integration": "linear", "source": "macro_connect", "sourceApp": "linear",
            "status": "degraded", "userCopy": "Linear is having trouble."}],
  "setBy": "<you>", "reason": "<why>"}'

# A connection's source app had no row (the drift log names it).
curl -sS -X PUT "${key[@]}" "$base/integrations" -d '{
  "rows": [{"integration": "hubspot", "source": "nango", "sourceApp": "hubspot-v2",
            "status": "deprecating"}],
  "setBy": "<you>", "reason": "catalog drift: nango hubspot-v2 had no row"}'

# Move an integration: its serving row goes deprecating and the new row
# serves.
curl -sS -X POST "${key[@]}" "$base/integrations/linear/move" -d '{
  "source": "nango", "sourceApp": "linear",
  "userCopy": "Reconnect Linear to keep it working.",
  "setBy": "<you>", "reason": "<why>"}'
```

A `PUT .../integrations` row replaces every field of that (integration,
source) row: send the current `endpoints` and `userCopy` too (read
them first). The status's `statusSince` and `statusSetBy` change only when
the status does. History:

```sql
SELECT changed_at, set_by, reason, kind, source, before->>'status', after->>'status'
FROM integration_catalog_history
WHERE integration_id = 'linear' ORDER BY changed_at DESC LIMIT 20;
```

App changes are kind `app`, with no source; their `before` and `after` are
the `integration_apps` row without `search`.

## Why hand-edited SQL is a bug

An `UPDATE integration_sources` skips every check above and writes no history:
nothing then says who changed what, when or why, and nothing stops a row
that drops an endpoint importers read (the overlay migration that moved
Notion's and Linear's imports off their API went in this way). The services
read the tables through a one-minute cache, and a table that breaks the
rules fails every read, loudly (`the catalog tables break the catalog's
rules`), rather than being guessed at. A migration that seeds rows writes
their history too, with `set_by` `migration:<name>`, as
`create_integration_catalog` does.

## Who served a call

Every call through a connection leaves one `info` event with target
`connectors::audit` ("connector call served"): API calls from the
connectors service, tool calls through the in-process toolset, and each MCP
exchange the sandbox egress proxy forwards. Its fields: `source`,
`source_app`, `connection` (the source's own id: Connect grant, Nango
connection, Composio or Pipedream account; a hash for direct servers and the
GitHub link), `upstream_request_id`, `owner` (SHA-256 of the user id, as
`agent_credentials::telemetry_id` writes it), `actor` and `actor_id`,
`integration`, `endpoint` (`api`, `mcp`, `mcp:<server>`), `method`, `path`
(the tool's name, or the API path as a template: its first segment and `{}`
for each later one, so `/repos/<owner>/<repo>/pulls?state=open` is
`/repos/{}/{}/{}`, because later segments and the query can name a user or a
file), `status`, `duration_ms` and `trace_id`. No bodies, credentials,
emails or server URLs.

In the log search: `@target:connectors::audit @source:nango` lists what
Nango served; add `@integration:<id>` for one app, `@status:failed` for calls
that got no answer, `@owner:<hash>` for one user (hash the user id the same
way). `trace_id` opens the call's trace.
