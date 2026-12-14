# forms_core

The domain: models, ports and services. No I/O. Family guide: [`forms`](../AGENTS.md).

## Map

- `activity`: What counts as activity in the forms domain.
- `events`: The durable `macro.forms` events other domains consume, activity among them.
- `models`: Domain models: the stored form, the submission ledger's states, commands, and the domain error.
- `collaboration`: A form's layout as a Loro document, so several editors can change it at once and merge without losing each oth…
- `drafts`: The durable collaborative layout and its validated relational projection.
- `entity_mutation`: The entity-mutation capabilities for forms: rename, move between folders, trash, restore and permanent delete.
- `ports`: Ports between the forms service and its adapters, and the service's own contract.
- `service`: The forms service: all authorization policy beyond receipt minting, and every use case's orchestration, over i…
- `sharing`: Sharing a form by explicit channel grants over `SharePermissionV2`, as a database is: no share link or team sh…
- `authoring`: Deterministic form authoring workflows.

## Boundaries

  from their owning cores; broker events and ports use `macro_event_broker_core`.

## Checks

- `just rust-test -p forms_core`
- `just rust-test -p forms_core` (includes the namespace regression).
