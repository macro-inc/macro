# import_notion_core

The domain: models, ports and services. No I/O. Family guide: [`import_notion`](../AGENTS.md).

## Map

- `databases`: Database placements and source resolution for import review.
- `inventory`: Walking a Notion workspace: everything in scope, every row of a data source, every member, and a page's whole…
- `macro_cells`: Notion data sources in Macro database terms: the column each property becomes and the cell each value becomes.
- `model`: Notion objects as the importer reads them: typed, flattened from the REST API's wire shapes, and stripped of e…
- `ports`: What the importer needs from Notion, and how a user's Notion is reached.
- `views`: Notion saved-view models and translation.

## Current source boundary

- Owns the original model, ports, inventory, and column/cell mapping.
- No connector or HTTP transport belongs in this core.
- `databases_types` remains the existing cell vocabulary dependency; resolved
  transitive purity is a separate gate, not established by this source split.
