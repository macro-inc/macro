# import_jira

Read-only Jira Cloud workspace inventory for the reviewed workspace importer in
`crates/importers/import`, which owns planning, authorization, approval and writes;
credentials belong to `connectors`. The typed inventory and read port are
`import_tracker_core::model`.

## Checks

- `just rust-test -p import_jira`

## Gotchas

- Never accept arbitrary GraphQL or request paths from callers. Inventory never
  writes to the connected provider.
- Keep pagination complete and reject cursors that repeat instead of silently
  truncating a workspace.
