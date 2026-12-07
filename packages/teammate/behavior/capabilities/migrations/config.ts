/**
 * The migrations area's names and limits. The runtime package carries its
 * migrations in `.migrations/<NN>/` (a manifest and the code that applies
 * it); a brain gets a migration's folder when the agent stages or answers
 * it (docs/design/brain-migrations.md in the Macro monorepo).
 */

export const settings = {
  /** The folder of migrations, in the runtime package and at the brain's root. */
  folder: '.migrations',
  /** A migration's manifest: frontmatter, and a longer explanation. */
  manifest: 'MIGRATION.md',
  /** A migration's code: `export const apply = async (repo: string): Promise<boolean>`. */
  main: 'main.ts',
  /** The trailer on the commit that applied a migration, naming its number. */
  trailer: 'Macro-Migration',
  /** Who decided, when nobody else is named. */
  agent: 'agent',
  /** The owner of the area's state: when each pending migration was raised and asked about. */
  owner: 'migrations',
  notes: 'pending.json',
  /** What the owner is yet to be told, under the area's run state: answers the agent made itself (`tell.ts`). */
  outbox: 'tell-owner.jsonl',
  /** The stream the area logs what went wrong to. */
  log: 'migrations',
  /** The standing schedule that looks for pending migrations once a day. */
  schedule: 'migrations-check',
  every: '1d',
} as const;

export const limits = {
  /** How long a migration's `apply` may run. */
  runTimeout: 2 * 60_000,
  /** How long applying or declining waits for the git lock. */
  lockWait: 60_000,
  /** How long after the last answer made outside a migrations wake its owner DM goes. */
  tellAfter: 60_000,
} as const;

/** How long before the owner is asked about a pending migration again. */
export const askAgainAfter = Temporal.Duration.from({ hours: 7 * 24 });
/** How long before a migration the agent decides itself is raised again. */
export const raiseAgainAfter = Temporal.Duration.from({ hours: 24 });
