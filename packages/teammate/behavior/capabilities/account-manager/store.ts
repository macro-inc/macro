/**
 * Private store for claimed account-manager API tokens, under `state/run/account-manager/tokens`.
 *
 * Only the agent's own process reads or writes this store: `state/run/` is
 * gitignored (never committed), and `hiding()` in `behavior/context/startup.ts`
 * bind-pins `state` and `state/run` and mounts a tmpfs over
 * `state/run/account-manager` in every sandboxed child process so scripts and
 * tools cannot read token files on disk.
 *
 * Mutations for the same person are serialized in-process so conditional
 * removal (`remove(person, onlyGrantId)`) is atomic with replacement (`put`).
 *
 * Pure over `Disk`, `join`, and an injected SHA-256 hex function.
 */
import type { KnownSecret } from '../../agent/pi/scrub.ts';
import type { Disk } from '../../context/disk.ts';
import {
  type ManagedAccountSummary,
  type StoredToken,
  StoredTokenSchema,
} from './wire.ts';

const extension = '.json';

export type TokenStore = {
  readonly get: (person: string) => Promise<StoredToken | undefined>;
  readonly getByGrantId: (grantId: string) => Promise<StoredToken | undefined>;
  readonly put: (record: Omit<StoredToken, 'version'>) => Promise<void>;
  /** Removes the stored token for `person`. When `onlyGrantId` is given, removes it only if it still matches that grant. */
  readonly remove: (person: string, onlyGrantId?: string) => Promise<boolean>;
  readonly removeByGrantId: (grantId: string) => Promise<boolean>;
  /** Lists managed accounts with stored tokens: opaque ids only, never token values. */
  readonly list: () => Promise<readonly ManagedAccountSummary[]>;
  /** Every stored token value, for committed transcript scrubbing (`heldSecrets`) only. */
  readonly secrets: () => Promise<readonly KnownSecret[]>;
};

export const tokenStore = ({
  disk,
  directory,
  join,
  hash,
}: {
  readonly disk: Pick<Disk, 'read' | 'write' | 'remove' | 'list'>;
  readonly directory: string;
  readonly join: (...parts: readonly string[]) => string;
  readonly hash: (value: string) => string;
}): TokenStore => {
  const fileFor = (person: string): string =>
    join(directory, `${hash(person)}${extension}`);

  // Serialize disk mutations per person so read-check-delete never races with put.
  const queues = new Map<string, Promise<unknown>>();
  const serialized = <Value>(
    person: string,
    work: () => Promise<Value>
  ): Promise<Value> => {
    const previous = queues.get(person) ?? Promise.resolve();
    const next = previous.catch(() => undefined).then(work);
    const tail = next.then(
      () => undefined,
      () => undefined
    );
    queues.set(person, tail);
    void tail.then(() => {
      if (queues.get(person) === tail) queues.delete(person);
    });
    return next;
  };

  const parse = (text: string | undefined): StoredToken | undefined => {
    if (text === undefined) return undefined;
    try {
      const parsed = StoredTokenSchema.safeParse(JSON.parse(text));
      return parsed.success ? parsed.data : undefined;
    } catch {
      return undefined;
    }
  };

  const all = async (): Promise<readonly StoredToken[]> => {
    const entries = await disk.list(directory);
    const records: StoredToken[] = [];
    for (const entry of entries) {
      if (!entry.endsWith(extension)) continue;
      const parsed = parse(await disk.read(join(directory, entry)));
      if (parsed !== undefined) records.push(parsed);
    }
    return records;
  };

  const removeLocked = async (
    person: string,
    onlyGrantId?: string
  ): Promise<boolean> => {
    const existing = parse(await disk.read(fileFor(person)));
    if (existing === undefined) return false;
    if (onlyGrantId !== undefined && existing.grantId !== onlyGrantId)
      return false;
    await disk.remove(fileFor(person));
    return true;
  };

  return {
    get: async (person) => parse(await disk.read(fileFor(person))),
    getByGrantId: async (grantId) =>
      (await all()).find((record) => record.grantId === grantId),
    put: (record) => {
      const checked = StoredTokenSchema.parse({ version: 1, ...record });
      return serialized(checked.person, () =>
        disk.write(fileFor(checked.person), `${JSON.stringify(checked)}\n`)
      );
    },
    remove: (person, onlyGrantId) =>
      serialized(person, () => removeLocked(person, onlyGrantId)),
    removeByGrantId: async (grantId) => {
      const records = await all();
      let removed = false;
      for (const record of records) {
        if (record.grantId !== grantId) continue;
        if (
          await serialized(record.person, () =>
            removeLocked(record.person, grantId)
          )
        )
          removed = true;
      }
      return removed;
    },
    list: async () =>
      (await all())
        .map(({ person, grantId, claimedAt }) => ({
          person,
          grantId,
          claimedAt,
        }))
        .sort((left, right) => left.person.localeCompare(right.person)),
    secrets: async () =>
      (await all()).map(({ token }) => ({
        name: 'ACCOUNT_MANAGER_TOKEN',
        value: token,
      })),
  };
};
