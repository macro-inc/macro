# Brain migrations

Numbered changes Macro asks existing teammates to make to their own
repositories (their brains). The design is
`docs/design/brain-migrations.md` in the Macro monorepo.

```
<NN>/                      the number, at least two digits: 01, 02, … 100
  MIGRATION.md             YAML frontmatter (number, title, why, requires, touches, ask_owner, reversible) + the explanation for the owner
  main.ts                  export const apply = async (repo: string): Promise<boolean>; idempotent, only `touches`, only node: imports
  test/<case>/before/…     a brain's files before
  test/<case>/after/…      and after
```

`agent_git` embeds every numbered folder (not this file) and commits a
requested one into a brain; the teammate answers with `applyMigration` or
`declineMigration` (`behavior/capabilities/migrations`). Make the same change
in `packages/starter-agent`. `bun test` checks every folder here
(`behavior/capabilities/migrations/test/catalog.test.ts`).
