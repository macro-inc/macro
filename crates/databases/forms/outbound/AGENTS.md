# forms_outbound

## What it is

Part of `forms` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `forms_core` and `collab_surface_core` ports (defaults disabled).
- `src/form_ids.rs` owns the repository-backed collaboration namespace adapter;
  `collaborative_layout::RepositoryFormIds` reexports that same type. Its source
  is also included by the core only for the existing outbound-gated regression.
- Used by: the `forms` facade and composition roots.

## Checks

- `cargo check -p forms_outbound --all-features --tests`
