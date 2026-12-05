# import_linear

Read-only Linear workspace inventory for the reviewed workspace importer in
`crates/importers/import`. Planning, authorization, approval and writes to Macro belong to
`import`; credentials belong to `connectors`.

## Gotchas

- Never accept arbitrary GraphQL or request paths from callers.
- Inventory never writes to the connected provider.
- Keep pagination complete and reject cursors that repeat instead of silently
  truncating a workspace.
