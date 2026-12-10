# Connector icons

Picks the icon of every vendor MCP server Macro lists itself (the custom
source's shipped metadata, `native_apps.json`). Run it when that catalog
changes, never per request:

    python3 -I tooling/connector_icons/resolve_icons.py

It rewrites each app's `icon_url`, records where each came from in
`icons.json` and writes `report.md` (coverage, apps sharing one vendor icon,
and the ones that need a look). Review the diff like any other data change.

- Fix a wrong or missing icon by pinning it in `overrides.json`: `url` for an
  exact image, `domain` for the site to search, and `why`. When a vendor site
  refuses scripts, its GitHub organization avatar is a good pin.
- The browser shows icons only through the image proxy, never straight from
  the vendor; a missing or broken one draws a monogram (`ConnectorIcon`).
- Only a vendor's own published icon (its site, manifest, MCP server or
  GitHub organization) identifies its integration. Don't pull icons from a
  third-party icon pack without checking its licence.
