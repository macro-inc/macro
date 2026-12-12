// flagPig's state: the declared flags (feature-flags.json), each at its
// declared `local` value unless overridden. Overrides live in memory and are
// saved, on request, to one git-ignored file beside the declared flags
// (`feature-flags.json.local`), the only place overrides persist. The file
// is read at start and again whenever it changes on disk.

import { readFileSync, renameSync, unlinkSync, writeFileSync } from 'node:fs';
import type { Declarations } from './declared';

/** Where a flag's value came from: an override wins over the declared `local` value. */
export type FlagSource = 'declared' | 'override';

export type Flag = { enabled: boolean; source: FlagSource };

export type Overrides = Record<string, boolean>;

/**
 * The flags the stack sets on every start: `FLAGPIG_ON` and `FLAGPIG_OFF`,
 * comma-separated keys, applied as unsaved overrides (they hold until the
 * next start unless saved). A key in both lists is refused;
 * `Store.start` ignores an undeclared one, with a warning.
 */
export function startupFlags(env: Record<string, string | undefined>): Overrides {
  const values: Overrides = {};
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

export class UndeclaredFlagError extends Error {
  constructor(readonly key: string) {
    super(`${key} is not declared in feature-flags.json; flagPig serves declared flags only`);
  }
}

/** An overrides file's overrides, and the keys in it no longer declared. */
export type FileOverrides = { overrides: Overrides; ignored: string[] };

/**
 * Read an overrides file: a JSON object of flag keys to `true` or `false`.
 * A missing or empty file has none. A key no longer declared (a flag
 * removed from feature-flags.json since it was saved) is left out and
 * listed in `ignored`. Anything else (not JSON, a non-boolean value)
 * throws: flagPig never guesses.
 */
export function readOverrides(path: string, declared: Declarations): FileOverrides {
  let raw: string;
  try {
    raw = readFileSync(path, 'utf8');
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return { overrides: {}, ignored: [] };
    throw error;
  }
  if (raw.trim() === '') return { overrides: {}, ignored: [] };
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch (error) {
    throw new Error(`${path} is not JSON: ${(error as Error).message}`);
  }
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
    throw new Error(`${path} must be a JSON object of flag keys to true or false`);
  }
  const overrides: Overrides = {};
  const ignored: string[] = [];
  for (const [key, value] of Object.entries(parsed)) {
    if (typeof value !== 'boolean') throw new Error(`${path}: ${key} must be true or false`);
    if (key in declared) overrides[key] = value;
    else ignored.push(key);
  }
  return { overrides, ignored: ignored.sort() };
}

const sorted = (overrides: Overrides): Overrides =>
  Object.fromEntries(Object.keys(overrides).sort().map((key) => [key, overrides[key]]));

const same = (a: Overrides, b: Overrides) => JSON.stringify(sorted(a)) === JSON.stringify(sorted(b));

/** The declared flags, the overrides served now, and the ones saved in `path`. */
export class Store {
  /** What flagPig serves: saved overrides plus unsaved edits. */
  private live: Overrides;
  /** What the overrides file holds. */
  private saved: Overrides;
  /** Why the file was last refused on a reload; cleared by a good read or a save. */
  private fileError: string | undefined;
  /** Undeclared keys in the file, ignored; a save drops them from it. */
  private ignoredInFile: string[];
  /** Undeclared keys in FLAGPIG_ON / FLAGPIG_OFF, ignored. */
  private ignoredAtStart: string[] = [];

  /** Reads the overrides file, ignoring undeclared keys; throws when it is unreadable or malformed. */
  constructor(
    readonly path: string,
    readonly declared: Declarations = {}
  ) {
    const file = readOverrides(path, declared);
    this.saved = file.overrides;
    this.ignoredInFile = file.ignored;
    this.live = { ...this.saved };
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
    return Object.hasOwn(this.live, key)
      ? { enabled: this.live[key], source: 'override' }
      : { enabled: declaration.local, source: 'declared' };
  }

  /** The override saved in the file for `key`, if any. */
  savedValue(key: string): boolean | undefined {
    return Object.hasOwn(this.saved, key) ? this.saved[key] : undefined;
  }

  /** Whether the overrides served differ from the saved ones. */
  unsaved(): boolean {
    return !same(this.live, this.saved);
  }

  /** The overrides served now. */
  overrides(): Overrides {
    return sorted(this.live);
  }

  /** The last refused reload of the file, if the file is still bad. */
  error(): string | undefined {
    return this.fileError;
  }

  /** Which undeclared keys are being ignored, and where they came from, if any are. */
  warning(): string | undefined {
    const parts: string[] = [];
    if (this.ignoredInFile.length) {
      parts.push(`${this.path} names flags no longer in feature-flags.json, ignored until the next save drops them: ${this.ignoredInFile.join(', ')}`);
    }
    if (this.ignoredAtStart.length) {
      parts.push(`FLAGPIG_ON/FLAGPIG_OFF name flags not in feature-flags.json, ignored: ${this.ignoredAtStart.join(', ')}`);
    }
    return parts.length ? parts.join('; ') : undefined;
  }

  /** Apply the startup flags (unsaved): declared keys are overridden, the rest ignored with a {@link warning}. */
  start(values: Overrides): void {
    const declared = Object.entries(values).filter(([key]) => key in this.declared);
    this.ignoredAtStart = Object.keys(values).filter((key) => !(key in this.declared)).sort();
    this.override(Object.fromEntries(declared));
  }

  /** Override a declared flag (unsaved); throws {@link UndeclaredFlagError} for any other key. */
  set(key: string, enabled: boolean): Flag {
    this.override({ [key]: enabled });
    return this.get(key) as Flag;
  }

  /** Override each of `values` (unsaved); all must be declared. */
  override(values: Overrides): void {
    for (const key of Object.keys(values)) this.require(key);
    Object.assign(this.live, values);
  }

  /** Drop an override (unsaved): the flag goes back to its declared `local` value. */
  unset(key: string): Flag {
    this.require(key);
    delete this.live[key];
    return this.get(key) as Flag;
  }

  /** Drop every override (unsaved). */
  clear(): void {
    this.live = {};
  }

  /** Back to the saved overrides, dropping unsaved edits. */
  revert(): void {
    this.live = { ...this.saved };
  }

  /** Write the overrides served now to the file; with none, remove it. */
  save(): void {
    const overrides = sorted(this.live);
    if (Object.keys(overrides).length === 0) {
      try {
        unlinkSync(this.path);
      } catch (error) {
        if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error;
      }
    } else {
      // A temp file and a rename, so a crash mid-write never tears the file.
      const temp = `${this.path}.tmp`;
      writeFileSync(temp, `${JSON.stringify(overrides, null, 2)}\n`);
      renameSync(temp, this.path);
    }
    this.saved = overrides;
    this.fileError = undefined;
    this.ignoredInFile = [];
  }

  /**
   * Read the file again after it changed on disk (an edit by hand, a
   * checkout): its overrides replace the served ones, unsaved edits
   * included. Undeclared keys are ignored ({@link warning} names them). A
   * bad file is refused: the served overrides stay and {@link error} says
   * why. Returns whether anything changed.
   */
  reload(): boolean {
    let next: Overrides;
    try {
      const file = readOverrides(this.path, this.declared);
      next = file.overrides;
      this.ignoredInFile = file.ignored;
    } catch (error) {
      this.fileError = (error as Error).message;
      return false;
    }
    this.fileError = undefined;
    if (same(next, this.saved)) return false;
    this.saved = next;
    this.live = { ...next };
    return true;
  }
}
