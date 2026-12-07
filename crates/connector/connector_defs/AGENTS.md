# connector_defs

The connector service's provider definitions (one YAML file per provider,
the format in `connector_core::provider_def`), embedded at build time, the
map from Macro Connect's apps to them, and the URL goldens that pin what
vendors hold. Group guide: [`connector`](../AGENTS.md).

## Map

- `definitions/<id>.yaml`: one provider each, file stem = ID; `build.rs`
  embeds them, `definitions()` parses them (`deny_unknown_fields`).
- `connect_apps.yaml` / `connect_apps()`: Macro Connect `app_id` (and
  `<app>:api` rows, Datadog per site) → provider ID, for the grant
  migration.
- `fixtures/authorize/`: Connect's authorize URLs per host and app, and each
  host's Client ID Metadata Document, made by `generate.py` from Connect's
  registry and code (README there); `fixtures/discovery/`: Connect's
  recorded vendor discovery, served by the URL test's fake vendors.
- `GAPS.md`: what the format can't say, and what each definition does
  instead.
- `tests/definitions.rs`: parse, catalog check, conformance journey;
  `tests/urls.rs`: the URL goldens.

## Gotchas

- IDs follow Nango's provider keys (`google-mail`, `google-sheet`); MCP
  servers are `<key>-mcp`. An own-client MCP server is `oauth2_code` with
  `api.mcp_endpoint`, `pkce: true` and Connect's `resource` in `params`.
- Never generate a golden from the definitions: the goldens come from
  Connect's code, so the test compares two independent sources.
- Hook names are registered in the core (connector-catalog,
  connector-mcp); a new one is agreed there first.
- New identify endpoints and API bases need a vendor-docs source in a
  comment.
- Every definition passes its journey and goldens except the ones MCP
  authorization still owes (connector-mcp); the parse, map and
  `fixture_check_*` tests stay green.

## Checks

- `cargo test -p connector_defs` (parse, map and fixture checks green)
- `python3 -I fixtures/authorize/generate.py ~/macro-connect 30d466b`
  leaves `git diff` empty
