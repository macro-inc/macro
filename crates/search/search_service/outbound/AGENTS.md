# search_service_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`search_service`](../AGENTS.md).

## Map

- `adapters`: The adapters the search routes read through, over Postgres and OpenSearch.
- `agent_session`: Read adapters consume the agent-session domain service.
- `content_index`: OpenSearch behind the content source of unified search.
- `email_correspondents`: Postgres and OpenSearch reads behind `from:` and `to:` correspondent autocomplete in Mail search.
- `email_search`: Postgres reads behind email search scoping.
- `operator_names`: Postgres reads behind the names typed into search operators, through the queries the tag, inbox and channel na…
- `people_names`: The people a name typed into a search operator names, read from the viewer's contact directory by the contact…
- `term_matching`: Feature-flag backed rollout of dynamic multi-term matching.
