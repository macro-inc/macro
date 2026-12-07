# import_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`import`](../AGENTS.md).

## Map

- `document_properties`: Applies properties recovered from an external document to a Macro document.
- `gateway_notifier`: Connection-gateway implementation of the import service's notify hook.
- `import_rollout`: Each source's import rollout read from the user's feature flags: an import still being rolled out ([`ImportSou…
- `slack_api_source`: Live Slack workspace reads through Slack's Web API (`conversations.list`, `conversations.members`, `users.list`) over the user's Slack connection.
- `source_api_access`: Whether Macro can read a source's API for a user, from the connectors services' `provides_api`.
- `pg_import_repo`: Postgres implementation of `ImportRepo`.
- `source_binding`: Transaction-aware source binding for import composition roots.
