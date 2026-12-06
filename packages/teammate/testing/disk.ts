import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Disk } from '../behavior/context/disk.ts';

/** The disk a test is given, and what it can see of it. */
export type MemoryDisk = Disk & {
  /** Every file, by path. */
  readonly files: Map<string, string>;
  /** Puts a file there as if it had always been, changed now. */
  readonly seed: (path: string, text: string) => void;
};

/**
 * A disk in memory. Directories exist when something is in them. A file's
 * modified time is the clock's time of its last write, so code that decides by
 * age (an index older than its entries, a retention window) can be tested by
 * moving the clock; without a clock every file changed at the epoch.
 */
export const memoryDisk = (
  initial: Readonly<Record<string, string>> = {},
  clock?: Pick<Clock, 'now'>
): MemoryDisk => {
  const files = new Map<string, string>();
  const times = new Map<string, Temporal.Instant>();
  const epoch = Temporal.Instant.fromEpochMilliseconds(0);
  const touch = (path: string) => times.set(path, clock?.now() ?? epoch);
  const put = (path: string, text: string) => {
    files.set(path, text);
    touch(path);
  };
  for (const [path, text] of Object.entries(initial)) put(path, text);
  return {
    files,
    seed: put,
    read: async (path) => files.get(path),
    create: async (path, text) => {
      if (files.has(path)) return false;
      put(path, text);
      return true;
    },
    write: async (path, text) => put(path, text),
    append: async (path, text) => put(path, `${files.get(path) ?? ''}${text}`),
    remove: async (path) => {
      for (const name of [...files.keys()])
        if (name === path || name.startsWith(`${path}/`)) {
          files.delete(name);
          times.delete(name);
        }
    },
    rename: async (from, to) => {
      const text = files.get(from);
      if (text === undefined) return false;
      files.delete(from);
      times.delete(from);
      put(to, text);
      return true;
    },
    list: async (directory) =>
      [
        ...new Set(
          [...files.keys()]
            .filter((name) => name.startsWith(`${directory}/`))
            .map((name) => name.slice(directory.length + 1).split('/')[0] ?? '')
        ),
      ].sort(),
    exists: async (path) =>
      files.has(path) ||
      [...files.keys()].some((name) => name.startsWith(`${path}/`)),
    modified: async (path) => (files.has(path) ? times.get(path) : undefined),
    makeDirectory: async () => undefined,
  };
};
