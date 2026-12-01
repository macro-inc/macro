/**
 * The migrations area's names and limits. A brain's migrations are its
 * `.migrations/<NN>/` folders, each a manifest and the code that applies it
 * (docs/design/brain-migrations.md in the Macro monorepo).
 */

export const settings = {
  /** The folder of migrations at the repository's root. */
  folder: '.migrations',
  /** A migration's manifest: frontmatter for its state, and a body for the owner. */
  manifest: 'MIGRATION.md',
  /** A migration's code: `export const apply = async (repo: string): Promise<boolean>`. */
  main: 'main.ts',
  /** The trailer on the commit that applied a migration, naming its number. */
  trailer: 'Macro-Migration',
  /** Who decided, when nobody else is named. */
  agent: 'agent',
} as const;

export const limits = {
  /** How long a migration's `apply` may run. */
  runTimeout: 2 * 60_000,
  /** How long applying or declining waits for the git lock. */
  lockWait: 60_000,
} as const;
