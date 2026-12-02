# Brain migrations

Numbered changes this runtime suggests its teammates make to their own
repositories (their brains). A runtime update brings them; the teammate
finds the ones its brain hasn't answered, usually asks its owner, and
applies, adapts or declines each. The design is
`docs/design/brain-migrations.md` in the Macro monorepo.

```
<NN>/                      the number, at least two digits: 01, 02, … 100
  MIGRATION.md             YAML frontmatter (number, title, why, owner_message, requires?, touches, ask_owner? (default true), reversible) + a longer explanation
  main.ts                  export const apply = async (repo: string): Promise<boolean>; idempotent, only `touches`, only node: imports
  test/<case>/before/…     a brain's files before
  test/<case>/after/…      and after
```

The teammate reads them from here (`behavior/capabilities/migrations`); a
brain gets `.migrations/<NN>/{MIGRATION.md,main.ts}` only when it stages or
answers one, with the answer written into the frontmatter: that is the
record Macro indexes. Make the same change in `packages/starter-agent`.
`bun test` checks every folder here
(`behavior/capabilities/migrations/test/catalog.test.ts`).
