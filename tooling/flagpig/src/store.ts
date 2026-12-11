// flagPig's state: the declared flags (feature-flags.json), each at its
// declared local value unless edited. Only local edits are persisted, as
// JSON at one path, written on every change.

import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import type { Declarations } from './declared';

/** Where a flag's value came from: a local edit (dashboard/CLI) wins over the declared local value. */
export type FlagSource = 'declared' | 'local';

export type Flag = { enabled: boolean; source: FlagSource };

/** The state file: each local edit. Older files' other entries are ignored. */
type State = { flags: Record<string, Flag> };

/**
 * The flags the stack sets on every start: `FLAGPIG_ON` and `FLAGPIG_OFF`,
 * comma-separated keys, applied as local values (a dashboard flip holds until
 * the next start). A key in both lists is refused; `Store.putLocal` refuses
 * an undeclared one.
 */
export function startupFlags(env: Record<string, string | undefined>): Record<string, boolean> {
  const values: Record<string, boolean> = {};
  const lists: [string, boolean][] = [
    ['FLAGPIG_ON', true],
    ['FLAGPIG_OFF', false],
  ];
  for (const [name, enabled] of lists) {
    for (const raw of (env[name] ?? '').split(',')) {
      const key = raw.trim();
      if (key === '') continue;
      if (key in values) throw new Error(`${key} is in both FLAGPIG_ON and FLAGPIG_OFF`);
      values[key] = enabled;
    }
  }
  return values;
}

/** Read a state file's local edits. A missing or empty file has none. */
export function readLocal(path: string): Record<string, boolean> {
  let raw: string;
  try {
    raw = readFileSync(path, 'utf8');
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return {};
    throw error;
  }
  if (raw.trim() === '') return {};
  let parsed: { flags?: Record<string, { enabled?: unknown; source?: unknown }> } | null;
  try {
    parsed = JSON.parse(raw);
  } catch (error) {
    console.error(`flagpig: ${path} is not JSON (${(error as Error).message}); starting with no local edits`);
    return {};
  }
  const { flags } = parsed ?? {};
  const local: Record<string, boolean> = {};
  for (const [key, flag] of Object.entries(flags ?? {})) {
    if (flag?.source === 'local' && typeof flag.enabled === 'boolean') local[key] = flag.enabled;
  }
  return local;
}

export class UndeclaredFlagError extends Error {
  constructor(readonly key: string) {
    super(`${key} is not declared in feature-flags.json; flagPig serves declared flags only`);
  }
}

/** The declared flags and their local edits, saved to `path` after every change. */
export class Store {
  private readonly local: Record<string, boolean> = {};

  /** Loads the local edits of declared flags; an edit of a flag no longer declared is dropped. */
  constructor(
    private readonly path: string,
    readonly declared: Declarations = {}
  ) {
    for (const [key, enabled] of Object.entries(readLocal(path))) {
      if (key in declared) this.local[key] = enabled;
    }
    this.save();
  }

  private save(): void {
    // A temp file and a rename, so a crash mid-write never tears the state.
    const temp = `${this.path}.tmp`;
    writeFileSync(temp, `${JSON.stringify({ flags: this.flags() } satisfies State, null, 2)}\n`);
    renameSync(temp, this.path);
  }

  private require(key: string): void {
    if (!(key in this.declared)) throw new UndeclaredFlagError(key);
  }

  /** Every declared flag, sorted by key. */
  flags(): Record<string, Flag> {
    return Object.fromEntries(
      Object.keys(this.declared)
        .sort()
        .map((key) => [key, this.get(key) as Flag])
    );
  }

  /** A declared flag, or undefined for any other key. */
  get(key: string): Flag | undefined {
    const declaration = this.declared[key];
    if (!declaration) return undefined;
    return key in this.local
      ? { enabled: this.local[key], source: 'local' }
      : { enabled: declaration.local, source: 'declared' };
  }

  /** Set a declared flag locally; throws {@link UndeclaredFlagError} for any other key. */
  set(key: string, enabled: boolean): Flag {
    this.putLocal({ [key]: enabled });
    return this.get(key) as Flag;
  }

  /** Set each of `values` locally, saved once; all must be declared. */
  putLocal(values: Record<string, boolean>): void {
    for (const key of Object.keys(values)) this.require(key);
    Object.assign(this.local, values);
    this.save();
  }

  /** Drop a local edit: the flag goes back to its declared local value. */
  unset(key: string): Flag {
    this.require(key);
    delete this.local[key];
    this.save();
    return this.get(key) as Flag;
  }
}
