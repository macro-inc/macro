# forms_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`forms`](../AGENTS.md).

## Map

- `collaborative_layout`: Forms use the owning collaboration domain for their durable layout.
- `entity_access_directory`: Which forms a user reaches through grants, asked of the owning `entity_access` domain, whose source-id and hig…
- `gateway_event_publisher`: Form liveness through the connection gateway: a ping to the form's entity naming only the form.
- `pg_forms_repo`: Postgres persistence for forms, their layouts and the submission ledger.
- `static_file_images`: The files a form's branding shows, as the static-file service records them.
- `system_clock`: The wall clock.
- `authoring_access`: Authoring permission adapter.
- `authoring_booking`: Authorized scheduling destination adapter.
- `authoring_editor`: Shared AI editing worker adapter.
- `wiring`: The one assembly of the forms service from its Postgres adapters, so every host runs the same SQL; hosts suppl…

## Boundaries

- `src/form_ids.rs` owns the repository-backed collaboration namespace adapter;
  `collaborative_layout::RepositoryFormIds` reexports that same type; its
  Postgres test is `pg_forms_repo/test/form_ids.rs`.
