# source_pipedream

Pipedream as a source, from Macro's own `pipedream_mcp_connections` rows
(`provider = 'pipedream'`) only. Pipedream is never called: connecting is
refused as unavailable, calls fail as unavailable (an `UpstreamError`, so
the service answers an outage), removing deletes the row and revokes
nothing. `apps()` lists the stored directory snapshot
(`integrations_outbound::app_metadata`, `pipedream_apps.json`).

## Gotchas

- Only `integration_catalog` may depend on this crate.
- Never add a Pipedream client back: the catalog deprecates every Pipedream
  row, and the source's whole job is listing and removing what users held.
- A row under an old slug (`slack_v2`) also reports the slug it folds to
  (`ALIASES` in `source.rs`), so either catalog row matches it.
