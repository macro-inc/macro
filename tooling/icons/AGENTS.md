# Entity icon catalog tooling

Generates the shared entity icon catalog in `packages/entity-icons/` (frontend
rendering and backend validation, not navigation icons) from approved SVGs and
metadata. Artwork, names, aliases and sections: `packages/entity-icons/AGENTS.md`.
Adding, redrawing, retiring or renaming icons:
`docs/design/entity-appearance.md#icon-catalog-maintenance`.

## Checks

From the repository root: `bun tooling/icons/generate-entity-icons.ts --check`,
`bun test tooling/icons/generate-entity-icons.test.ts` and `just check`, plus
the maintenance guide's frontend and backend checks for catalog changes.

## Gotchas

- Keep generator paths and configuration in the named constants at the top of
  `generate-entity-icons.ts`, reused for reads, writes, Git history and
  diagnostics. Git history paths stay repository-relative.
- Preserve every committed name across all merge parents and both manifest
  locations; permanence checks need a full clone.
- Edit source SVGs and metadata, never generated catalogs or label files.
