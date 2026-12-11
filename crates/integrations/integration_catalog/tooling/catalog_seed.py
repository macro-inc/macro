"""Generate the migration that creates and seeds the connector catalog.

The seed is the catalog's target state: one table for every user, at most
one serving row per integration, and a row for every integration x source
an existing connection holds. Its literal lists come from files in this
repository and from Macro Connect's app registry at a pinned revision; this
script writes them into the migration so the migration stays reviewable and
regenerable:

    git -C ~/connect fetch origin
    python3 -I crates/integrations/integration_catalog/tooling/catalog_seed.py \
        --connect ~/connect \
        --fixture crates/macro_db/macro_db_migrator/src/test/integration_catalog_connect_prod.txt \
        > crates/macro_db/macro_db_client/migrations/<file>.sql

The registry is read from the git objects of `--connect` at `CONNECT_REV`
(`git show`), never from its working tree, so the checkout is not changed.
`--fixture` writes the providers Connect serves in prod at that revision;
the migrator test checks the seed's serving `macro_connect` rows against it.

Inputs:
- the `mcp_overlays` migrations: the vendor MCP servers (slug -> URL) of
  Macro's built-in directory, which the `native` source serves, replayed from their INSERTs and DELETEs. The seed
  itself reads the `mcp_overlays` table; the replay only names the folds.
- `native_apps.json`: the vendor servers' display names.
- `pipedream_apps.json`: Pipedream's app snapshot (keys).
- `source_nango/src/tools.json`: the apps Nango is configured for, with their
  Nango integration keys below (`NANGO_KEYS`).
- `source_composio/src/models.rs` `TOOLKIT_APPS`: Composio toolkit slug ->
  Macro app id; `COMPOSIO_TOOLKITS` below.
- Connect's registry: `apps/*/manifest/definition.toml` (`id`, `name`,
  `enabled.prod`, `[[mcp]] name, url`).

The generator fails when two serving integrations it can see share a display
name (two tiles for one app), unless `SAME_NAME` lists the name, and when
two Connect providers fold onto one integration.

A deployed migration never changes: once it has run anywhere, this script
documents it. (Since `catalog_split_integration_apps` the per-source table it
seeds is `integration_sources`, read by old code through the `integrations`
view.)

With `--apps`, it writes instead the VALUES list of
`catalog_split_integration_apps`: one (id, name, description) per integration
it can name, for `integration_apps`. The name is `APP_OVERRIDES`', else
Connect's provider name, else the vendor server's, else Pipedream's; the
description `APP_OVERRIDES`', else the vendor server's, else Pipedream's.
The migration names the integrations it lists no row for by their id in
words.
"""

import argparse
import glob
import json
import os
import re
import subprocess
import sys
import tomllib

HERE = os.path.dirname(os.path.abspath(__file__))
INTEGRATIONS = os.path.normpath(os.path.join(HERE, "..", ".."))
REPO = os.path.normpath(os.path.join(INTEGRATIONS, "..", ".."))
MIGRATIONS = os.path.join(REPO, "crates", "macro_db", "macro_db_client", "migrations")
SLUG = re.compile(r"^[a-z0-9_-]+$")

# Connect's registry at this revision of its main branch (Forgejo `origin`).
CONNECT_REV = "3cb38bf1dcf333d544bf15558841581320d15b96"

# Pipedream renamed slugs; the integration keeps Macro's id.
ALIASES = {"slack_v2": "slack"}

# Nango integration keys, as created in both Nango environments
# (docs/runbooks/nango.md): Macro app id -> key.
NANGO_KEYS = {"hubspot": "hubspot", "microsoft_teams": "microsoft-teams", "slack": "slack"}

# Composio toolkits with an enabled auth config in Composio's dev project
# (GET /api/v3.1/auth_configs, 2026-12-09). The app id is `TOOLKIT_APPS`'s,
# else the slug with `-` as `_`.
COMPOSIO_TOOLKITS = ["slack"]

# Connect providers outside its registry: the fake app of the local connector
# (`connector_testkit::fake_app`), which only a local stack's Connect lists.
# Never serving in the seed; the local stack's bootstrap moves it.
LOCAL_CONNECT_PROVIDERS = ["fake-mcp"]

# Connect providers folded onto a vendor server the rules below miss: the
# same vendor server under another path.
FOLDS = {
    # Apollo's server is two vendor-server entries (apollo_io, apollo_io_oauth).
    "apollo-mcp": "apollo_io",
    # mcp.vercel.com/ at Connect, mcp.vercel.com/v1/mcp as an overlay.
    "vercel-mcp": "vercel_token_auth",
}

# Display names two serving integrations may share: two vendor-server
# entries at one server, both listed before the catalog (each has users).
SAME_NAME = {"Apify", "Klaviyo", "Mixpanel", "Neon", "Voluum"}

SEED_BY = "migration:create_integration_catalog"

# Integrations whose name and description no source has right: Connect's
# multi-server providers, one grant each, named for what the grant reaches
# (Connect apps/google and apps/microsoft manifests, `[[mcp]]`).
APP_OVERRIDES = {
    "google": (
        "Google Drive, Docs & Sheets",
        "Files in Google Drive, documents in Google Docs and spreadsheets in Google Sheets, "
        "through one Google account.",
    ),
    "microsoft": (
        "Microsoft OneDrive, Excel & SharePoint",
        "Files in OneDrive and SharePoint, Excel workbooks, OneNote notebooks, Bookings "
        "calendars and Entra ID directory users, through one Microsoft work or school account.",
    ),
}

# What users are told while Pipedream's connections can't be used; never
# names it (apps/web settings-integrations `pipedreamOutage`).
PIPEDREAM_COPY = "We are currently experiencing an upstream issue with third party AI connections (MCPs)."


def quote(value):
    if value is None:
        return "NULL"
    if isinstance(value, bool):
        return "true" if value else "false"
    return "'" + value.replace("'", "''") + "'"


def values(rows, indent="    "):
    lines = [indent + "(" + ", ".join(quote(v) for v in row) + ")" for row in rows]
    return ",\n".join(lines)


def find_one(name):
    """A data file under crates/integrations, wherever its crate keeps it."""
    found = sorted(glob.glob(os.path.join(INTEGRATIONS, "**", name), recursive=True))
    found = [path for path in found if "/target/" not in path]
    if len(found) != 1:
        sys.exit(f"expected one {name} under crates/integrations, found {found}")
    return found[0]


def overlays():
    """The live `mcp_overlays` rows, replayed from the migrations: slug -> URL."""
    live = {}
    for path in sorted(glob.glob(os.path.join(MIGRATIONS, "*.sql"))):
        if path.endswith(".down.sql") or "create_integration_catalog" in path:
            continue
        with open(path, encoding="utf-8") as f:
            text = re.sub(r"--[^\n]*", "", f.read())
        if "mcp_overlays" not in text:
            continue
        for statement in text.split(";"):
            if re.search(r"INSERT\s+INTO\s+mcp_overlays", statement):
                for slug, url in re.findall(r"\('([a-z0-9_-]+)',\s*'([^']+)'\)", statement):
                    live[slug] = url
            elif re.search(r"DELETE\s+FROM\s+mcp_overlays", statement):
                for slug in re.findall(r"'([a-z0-9_-]+)'", statement):
                    live.pop(slug, None)
            elif re.search(r"(UPDATE|ALTER|TRUNCATE)\s+(TABLE\s+)?mcp_overlays", statement):
                sys.exit(f"{path} changes mcp_overlays in a way this replay can't follow")
    return live


def native_names():
    with open(find_one("native_apps.json"), "rb") as f:
        return {slug: meta.get("name") for slug, meta in json.load(f).items()}


def app_metadata(name):
    """An app_metadata JSON file: slug -> (name, description), blanks dropped."""
    with open(find_one(name), "rb") as f:
        apps = json.load(f)
    clean = lambda text: (text or "").strip() or None
    return {slug: (clean(meta.get("name")), clean(meta.get("description"))) for slug, meta in apps.items()}


def app_rows(registry, folded):
    """(id, name, description) for every integration the inputs name."""
    native = app_metadata("native_apps.json")
    pipedream = app_metadata("pipedream_apps.json")
    connect = {
        folded[provider]: ((definition.get("name") or "").strip() or None, None)
        for provider, definition in registry.items()
    }
    rows = []
    for app in sorted(set(native) | set(pipedream) | set(connect) | set(APP_OVERRIDES)):
        if not SLUG.match(app):
            continue
        layers = [APP_OVERRIDES.get(app), connect.get(app), native.get(app), pipedream.get(app)]
        name = next((layer[0] for layer in layers if layer and layer[0]), None)
        description = next((layer[1] for layer in layers if layer and layer[1]), None)
        if name:
            rows.append((app, name, description))
    return rows


def pipedream_slugs():
    with open(find_one("pipedream_apps.json"), "rb") as f:
        slugs = sorted(json.load(f))
    bad = [s for s in slugs if not SLUG.match(s)]
    if bad:
        sys.exit(f"pipedream_apps.json has slugs that are not app ids: {bad}")
    return slugs


def nango_apps():
    with open(os.path.join(INTEGRATIONS, "sources", "source_nango", "src", "tools.json"), "rb") as f:
        apps = sorted(json.load(f))
    missing = [a for a in apps if a not in NANGO_KEYS]
    if missing:
        sys.exit(f"tools.json apps with no Nango key in NANGO_KEYS: {missing}")
    return [(app, NANGO_KEYS[app]) for app in apps]


def toolkit_apps():
    path = os.path.join(INTEGRATIONS, "sources", "source_composio", "src", "models.rs")
    with open(path, encoding="utf-8") as f:
        source = f.read()
    block = re.search(r"TOOLKIT_APPS: &\[\(&str, &str\)\] = &\[(.*?)\];", source, re.S)
    if not block:
        sys.exit("TOOLKIT_APPS not found in source_composio/src/models.rs")
    return sorted(re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', block.group(1)))


def composio_apps(toolkits):
    names = dict(toolkits)
    apps = []
    for toolkit in sorted(COMPOSIO_TOOLKITS):
        app = names.get(toolkit, toolkit.replace("-", "_"))
        if not SLUG.match(app):
            sys.exit(f"Composio toolkit {toolkit} is not an app id")
        apps.append((app, toolkit))
    return apps


def git(checkout, *args):
    result = subprocess.run(["git", "-C", checkout, *args], capture_output=True, check=False)
    if result.returncode != 0:
        sys.exit(
            f"git {' '.join(args)} failed in {checkout}: {result.stderr.decode().strip()}\n"
            f"(fetch Connect's origin first: git -C {checkout} fetch origin)"
        )
    return result.stdout


def connect_registry(checkout):
    """Connect's providers at CONNECT_REV: id -> definition."""
    listing = git(checkout, "ls-tree", "-r", "--name-only", CONNECT_REV, "apps").decode()
    paths = sorted(p for p in listing.splitlines() if re.fullmatch(r"apps/[^/]+/manifest/definition\.toml", p))
    if not paths:
        sys.exit(f"no apps/*/manifest/definition.toml in {checkout} at {CONNECT_REV}")
    registry = {}
    for path in paths:
        definition = tomllib.loads(git(checkout, "show", f"{CONNECT_REV}:{path}").decode())
        registry[definition["id"]] = definition
    return registry


def prod_enabled(definition):
    return bool(definition.get("enabled", {}).get("prod", True))


def servers(definition):
    return [server["name"] for server in definition.get("mcp", [])]


def norm_url(url):
    return url.rstrip("/")


def fold(registry, live):
    """Connect provider id -> Macro integration id (§6.3 of the catalog plan)."""
    by_url = {}
    for slug, url in live.items():
        by_url.setdefault(norm_url(url), []).append(slug)

    folded = {}
    for provider, definition in registry.items():
        target = provider
        urls = [norm_url(server["url"]) for server in definition.get("mcp", []) if "url" in server]
        if provider in FOLDS:
            target = FOLDS[provider]
            if target not in live:
                sys.exit(f"FOLDS names {target}, which is no vendor server")
        elif provider.endswith("-mcp"):
            base = provider[: -len("-mcp")]
            at_url = by_url.get(urls[0], []) if len(urls) == 1 else []
            if base in live and base != "github":
                target = base
            elif len(at_url) == 1 and at_url[0] != "github":
                target = at_url[0]
            elif len(at_url) > 1:
                sys.exit(f"{provider} is at the URL of several vendor servers {at_url}: add it to FOLDS")
        folded[provider] = target

    # An API-only provider whose plain id is an MCP integration elsewhere
    # (Connect's `notion` beside `notion-mcp` -> `notion`) is `<id>_api`.
    mcp_targets = {target for provider, target in folded.items() if servers(registry[provider])}
    for provider, definition in registry.items():
        if not servers(definition) and folded[provider] == provider and (provider in mcp_targets or provider in live):
            folded[provider] = f"{provider}_api"

    seen = {}
    for provider, target in sorted(folded.items()):
        if not SLUG.match(target):
            sys.exit(f"{provider} folds onto {target}, which is not an app id")
        if target in seen:
            sys.exit(f"{seen[target]} and {provider} both fold onto {target}")
        seen[target] = provider
    return folded


def products(registry, folded, known):
    """A product is one MCP server of a provider whose grant covers several
    (Google's Drive), named `<provider>_<server>`, connected and called through
    the provider's connection. A single-server provider's server is the
    provider itself, unless its product name is an app Macro already knows."""
    rows = []
    for provider, definition in sorted(registry.items()):
        names = servers(definition)
        for server in names:
            product = f"{provider}_{server}"
            if SLUG.match(product) and (len(names) > 1 or product in known):
                rows.append((product, f"{provider}/{server}", folded[provider], prod_enabled(definition)))
    return rows


def check_names(registry, folded, product_rows, live, names):
    """Fail when two integrations the seed makes serving share a name."""
    serving = {"github": "GitHub"}
    connect_serving = {folded[p] for p, d in registry.items() if prod_enabled(d)}
    connect_serving |= {product for product, _, _, serves in product_rows if serves}
    for provider, definition in registry.items():
        if prod_enabled(definition):
            serving[folded[provider]] = definition.get("name") or provider
    for slug in live:
        if slug != "github" and slug not in connect_serving:
            serving[slug] = names.get(slug) or slug
    # Products are never listed alone.
    for product, _, _, _ in product_rows:
        serving.pop(product, None)
    by_name = {}
    for integration, name in sorted(serving.items()):
        by_name.setdefault(name.casefold(), []).append(integration)
    clashes = {
        name: ids for name, ids in by_name.items() if len(ids) > 1 and name not in {n.casefold() for n in SAME_NAME}
    }
    if clashes:
        sys.exit(f"serving integrations share a display name (fold them, or list the name in SAME_NAME): {clashes}")
    unused = {n for n in SAME_NAME if len(by_name.get(n.casefold(), [])) < 2}
    if unused:
        sys.exit(f"SAME_NAME lists names no longer shared: {sorted(unused)}")


TEMPLATE = """\
-- The connector catalog: which sources serve which integrations, and how
-- each is doing. Macro owns it, and it is the same for every user: the
-- serving row of each integration is where new connections go; every other
-- row keeps its connections working (`deprecating`, with a nudge to the
-- serving row) or lists them as must-reconnect (`deprecated`).
--
-- sources: one row per source (who runs sign-in, holds the vendor's token and
-- proxies calls) with a status that applies to every row on it.
-- integrations: one row per integration x source. A row is offered only
-- where its source currently lists `source_app`, so this seed is the
-- superset across environments. `part_of` names the integration whose
-- connection a row is reached through (Connect's products: Google Drive
-- through Google); such a row is never listed alone.
--
-- Write only through the catalog write path (CatalogAdmin, the internal
-- /internal/connectors/catalog routes; docs/runbooks/connector-catalog.md),
-- which checks each change and records it in integration_catalog_history.
-- Hand-edited SQL is a bug.
--
-- Generated by crates/integrations/integration_catalog/tooling/catalog_seed.py
-- (Connect registry at {connect_rev}); do not edit by hand.
--
-- Rows: every app a source can serve and every one an existing connection
-- holds, so every connection keeps a row through its own source:
-- - native: github (the account link) and every vendor MCP server of the
--   built-in directory (`mcp_overlays`). The custom source has no rows: a
--   server a user added by URL is routed by its URL.
-- - macro_connect: every provider in Connect's registry, folded onto Macro's
--   integration ids (`connect_rows` below: `x-mcp` onto the vendor server
--   `x`; API-only `notion` is `notion_api`), each product
--   (`<provider>_<server>` at `<provider>/<server>`, part of the provider's
--   integration), every provider a connection holds, and `fake-mcp`, the
--   local connector's fake app.
-- - nango, composio: the apps their vendor projects serve and every app a
--   connection holds.
-- - pipedream: every app of Pipedream's snapshot and every app a Pipedream
--   connection holds (`slack_v2` is the integration `slack`).
-- Serving, applied once, at most one row per integration (see the index):
-- native github, then Connect's providers enabled in prod at the pinned
-- revision (and their products), then the vendor server, then Nango, then
-- Composio. Every other row is `deprecating`; every Pipedream row is
-- `deprecated`. Nango and Composio start `deprecating` (they serve nothing
-- until turned on through the write path); Pipedream is `degraded` with
-- outage copy.
--
-- Agents pinned to a Connect provider id that now folds onto another
-- integration (`coda-mcp` -> `coda`) are re-pinned to the integration.
SET LOCAL lock_timeout = '1s';

CREATE TYPE serving_status AS ENUM ('healthy', 'degraded', 'deprecating', 'deprecated');

CREATE TABLE sources (
    id            text PRIMARY KEY
                  CHECK (id IN ('native', 'custom', 'macro_connect', 'nango', 'composio', 'pipedream')),
    status        serving_status NOT NULL,
    -- What users are told; never names the source.
    user_copy     text,
    status_since  timestamptz NOT NULL DEFAULT now(),
    status_set_by text NOT NULL
);

CREATE TABLE integrations (
    -- Macro's id for the integration (a ConnectorId), stable forever.
    integration_id text NOT NULL CHECK (integration_id ~ '^[a-z0-9_-]+$'),
    source         text NOT NULL REFERENCES sources (id),
    -- The source's own id for the app; only its adapter reads it.
    source_app     text NOT NULL CHECK (source_app <> '' AND source_app !~ '(^\\s|\\s$)'),
    status         serving_status NOT NULL,
    user_copy      text,
    -- Another integration on the same source whose connection this row is
    -- reached through; never listed alone.
    part_of        text CHECK (part_of <> integration_id),
    -- Macro endpoint name -> the source's name, where they differ.
    endpoints      jsonb NOT NULL DEFAULT '{{}}' CHECK (jsonb_typeof(endpoints) = 'object'),
    status_since   timestamptz NOT NULL DEFAULT now(),
    status_set_by  text NOT NULL,
    PRIMARY KEY (integration_id, source),
    UNIQUE (source, source_app),
    FOREIGN KEY (part_of, source) REFERENCES integrations (integration_id, source)
        DEFERRABLE INITIALLY DEFERRED
);

-- At most one serving row (healthy or degraded) per integration.
CREATE UNIQUE INDEX integrations_one_serving
    ON integrations (integration_id)
    WHERE status IN ('healthy', 'degraded');

-- Every change to either table, with the row before and after.
CREATE TABLE integration_catalog_history (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    changed_at     timestamptz NOT NULL DEFAULT now(),
    set_by         text NOT NULL,
    reason         text NOT NULL,
    kind           text NOT NULL CHECK (kind IN ('source', 'integration')),
    integration_id text,
    source         text NOT NULL,
    before         jsonb,
    after          jsonb,
    CHECK ((kind = 'source') = (integration_id IS NULL)),
    CHECK (before IS NOT NULL OR after IS NOT NULL)
);

CREATE INDEX integration_catalog_history_by_row
    ON integration_catalog_history (integration_id, source, changed_at);

WITH seeded AS (
    INSERT INTO sources (id, status, user_copy, status_set_by)
    VALUES
        ('native', 'healthy', NULL, '{seed_by}'),
        ('custom', 'healthy', NULL, '{seed_by}'),
        ('macro_connect', 'healthy', NULL, '{seed_by}'),
        ('nango', 'deprecating', NULL, '{seed_by}'),
        ('composio', 'deprecating', NULL, '{seed_by}'),
        ('pipedream', 'degraded', {pipedream_copy}, '{seed_by}')
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, source, after)
SELECT status_set_by, 'seeded', 'source', id, to_jsonb(seeded)
FROM seeded;

WITH
pipedream_snapshot (slug) AS (VALUES
{pipedream}
),
aliases (slug, integration_id) AS (VALUES
{aliases}
),
-- Connect's registry at the pinned revision, folded: its source app (the
-- provider id, or `<provider>/<server>` for a product), Macro's integration
-- id, the integration it is part of, and whether it serves (enabled in prod).
connect_rows (source_app, integration_id, part_of, serves) AS (VALUES
{connect}
),
nango_known (integration_id, source_app) AS (VALUES
{nango}
),
composio_toolkits (source_app, integration_id) AS (VALUES
{toolkits}
),
composio_known (integration_id, source_app) AS (VALUES
{composio}
),
-- Every row a source could hold. `rank` orders the sources for serving
-- (lower first), `preference` orders candidates for one row (listed before
-- held), and `may_serve` says whether the row can be the serving one.
candidates (rank, integration_id, source, source_app, part_of, preference, may_serve) AS (
    SELECT 0, 'github', 'native', 'github', NULL::text, 0, true
    UNION ALL
    SELECT 1, integration_id, 'macro_connect', source_app, part_of, 0, serves FROM connect_rows
    UNION ALL
    -- A held provider outside the registry keeps its id.
    SELECT DISTINCT 1, held.provider_id, 'macro_connect', held.provider_id, NULL, 1, false
    FROM connector_connections AS held
    WHERE NOT EXISTS (SELECT 1 FROM connect_rows WHERE connect_rows.source_app = held.provider_id)
    UNION ALL
    SELECT 2, app_slug, 'native', app_slug, NULL, 0, true
    FROM mcp_overlays WHERE app_slug <> 'github'
    UNION ALL
    -- A held connection names the key it was made under; prefer it.
    SELECT DISTINCT 3, app_slug, 'nango', integration_key, NULL, 0, true FROM nango_connections
    UNION ALL
    SELECT 3, integration_id, 'nango', source_app, NULL, 1, true FROM nango_known
    UNION ALL
    SELECT DISTINCT 4, held.app_slug, 'composio', coalesce(toolkit.source_app, held.app_slug), NULL, 0, true
    FROM composio_connections AS held
    LEFT JOIN composio_toolkits AS toolkit ON toolkit.integration_id = held.app_slug
    UNION ALL
    SELECT 4, integration_id, 'composio', source_app, NULL, 1, true FROM composio_known
    UNION ALL
    SELECT 5, slug, 'pipedream', slug, NULL, 0, false FROM pipedream_snapshot
    UNION ALL
    SELECT DISTINCT 5, app_slug, 'pipedream', app_slug, NULL, 1, false
    FROM pipedream_mcp_connections WHERE provider = 'pipedream'
),
-- A renamed slug is the integration it names, whichever source holds it.
folded AS (
    SELECT candidate.rank, coalesce(alias.integration_id, candidate.integration_id) AS integration_id,
           candidate.source, candidate.source_app, candidate.part_of, candidate.preference,
           candidate.may_serve
    FROM candidates AS candidate
    LEFT JOIN aliases AS alias ON alias.slug = candidate.integration_id
),
-- One row per integration on a source, and one integration per source app.
-- A held slug that is no app id (never a ConnectorId, so its connection
-- never counted) gets no row.
per_integration AS (
    SELECT DISTINCT ON (integration_id, source) *
    FROM folded
    WHERE integration_id ~ '^[a-z0-9_-]+$' AND source_app <> '' AND source_app !~ '(^\\s|\\s$)'
    ORDER BY integration_id, source, preference, source_app
),
seed_rows AS (
    SELECT DISTINCT ON (source, source_app) *
    FROM per_integration
    ORDER BY source, source_app, preference, integration_id
),
-- The serving row of each integration: the first that may serve.
ranked AS (
    SELECT *,
           CASE WHEN may_serve
                THEN row_number() OVER (
                    PARTITION BY integration_id, may_serve ORDER BY rank, preference, source)
           END AS serving_rank
    FROM seed_rows
),
seeded AS (
    INSERT INTO integrations (integration_id, source, source_app, status, part_of, status_set_by)
    SELECT row.integration_id, row.source, row.source_app,
           CASE WHEN row.source = 'pipedream' THEN 'deprecated'
                WHEN row.serving_rank = 1 THEN 'healthy'
                ELSE 'deprecating' END::serving_status,
           row.part_of, '{seed_by}'
    FROM ranked AS row
    RETURNING *
)
INSERT INTO integration_catalog_history (set_by, reason, kind, integration_id, source, after)
SELECT status_set_by, 'seeded', 'integration', integration_id, source, to_jsonb(seeded)
FROM seeded;

-- Agents pinned to a Connect provider id that folds onto another
-- integration follow it; a pin the agent already has under the new id
-- goes. Session snapshots (agent_session.mcp_servers) stay as they were.
WITH renamed (source_app, integration_id) AS (VALUES
{renamed}
),
duplicate AS (
    DELETE FROM agent_mcp_servers AS pin
    USING renamed
    WHERE pin.app_slug = renamed.source_app
      AND EXISTS (
          SELECT 1 FROM agent_mcp_servers AS other
          WHERE other.bot_id = pin.bot_id AND other.app_slug = renamed.integration_id)
    RETURNING pin.bot_id, pin.app_slug
)
UPDATE agent_mcp_servers AS pin
SET app_slug = renamed.integration_id
FROM renamed
WHERE pin.app_slug = renamed.source_app
  AND NOT EXISTS (
      SELECT 1 FROM duplicate
      WHERE duplicate.bot_id = pin.bot_id AND duplicate.app_slug = pin.app_slug);
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--connect", required=True, help="a git checkout of Macro Connect (read at CONNECT_REV)")
    parser.add_argument("--fixture", help="write Connect's prod-enabled providers here")
    parser.add_argument(
        "--apps", action="store_true", help="write the VALUES list of integration_apps names instead of the seed"
    )
    args = parser.parse_args()

    live = overlays()
    names = native_names()
    snapshot = pipedream_slugs()
    known = set(snapshot) | set(names)
    registry = connect_registry(os.path.expanduser(args.connect))
    folded = fold(registry, live)
    if args.apps:
        sys.stdout.write(values(app_rows(registry, folded)) + "\n")
        return
    product_rows = products(registry, folded, known)
    check_names(registry, folded, product_rows, live, names)

    connect = [(provider, folded[provider], None, prod_enabled(registry[provider])) for provider in sorted(registry)]
    connect += [(source_app, product, parent, serves) for product, source_app, parent, serves in product_rows]
    connect += [(provider, provider, None, False) for provider in LOCAL_CONNECT_PROVIDERS]
    connect.sort()
    # Agents pin MCP servers: an API-only provider (`notion` -> `notion_api`)
    # was never pinned, and its plain id stays the MCP integration's.
    renamed = sorted(
        (provider, target)
        for provider, target in folded.items()
        if provider != target and servers(registry[provider])
    )

    for provider, target in sorted(folded.items()):
        if provider != target:
            print(f"fold: {provider} -> {target}", file=sys.stderr)

    if args.fixture:
        with open(args.fixture, "w", encoding="utf-8") as f:
            f.write(f"# Connect's providers enabled in prod at {CONNECT_REV}; written by catalog_seed.py.\n")
            for provider in sorted(registry):
                if prod_enabled(registry[provider]):
                    f.write(provider + "\n")

    sys.stdout.write(
        TEMPLATE.format(
            connect_rev=CONNECT_REV,
            seed_by=SEED_BY,
            pipedream_copy=quote(PIPEDREAM_COPY),
            pipedream=values([(s,) for s in snapshot]),
            aliases=values(sorted(ALIASES.items())),
            connect=values(connect),
            nango=values(nango_apps()),
            toolkits=values(toolkit_apps()),
            composio=values(composio_apps(toolkit_apps())),
            renamed=values(renamed),
        )
    )


if __name__ == "__main__":
    main()
