# entity_kind

Shared entity identity and the appearance wire contract (validated icons and
named tag-palette values). Appearance storage, eligibility and authorization
belong to each entity domain. Catalog upkeep:
[entity appearance](../../../../docs/design/entity-appearance.md).

## Gotchas

- `src/appearance_icons.generated.rs` is generated: add SVGs only to
  `packages/entity-icons/svg/`, update picker names and nouns in
  `packages/entity-icons/sections.json`, and regenerate with
  `bun tooling/icons/generate-entity-icons.ts`.
- Deploy new server-allowed names before or with the web picker; the UI icon
  folder does not define stored names.
- Redraw under existing names, retire by removing section entries, or alias old
  names in `packages/entity-icons/aliases.json`; never delete a permanent name
  without a data migration.
- `packages/entity-icons/names.json` is append-only; generation checks its full
  history and the former manifest location.
- Validate emoji against the Unicode emoji lookup; never infer valid emoji from
  a Unicode block range.
