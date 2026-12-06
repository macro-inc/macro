/**
 * The teammate's Pi session files: `<directory>/<kind>/<id>.jsonl`, written
 * by Pi as each entry ends (synchronously, so a crash keeps every finished
 * entry). This process is the only writer of each: it keeps one live
 * `SessionManager` per file, and a second open of a file it has open gets
 * the same one, never a second writer on a stale leaf.
 */
import {
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { dirname } from 'node:path';
import {
  CURRENT_SESSION_VERSION,
  type SessionHeader,
  SessionManager,
} from '@earendil-works/pi-coding-agent';
import type { SessionKind, Sessions } from '../agent/pi/index.ts';

const extension = '.jsonl';
const lockExtension = '.lock';

const alive = (pid: number): boolean => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

/**
 * Takes a session's lock file for this process: the one writer across
 * processes (a script or `bin/agent` may only read a session). A lock left by
 * a process that is gone is taken over; one a live process holds refuses.
 */
const lock = (path: string): void => {
  try {
    writeFileSync(path, String(process.pid), { flag: 'wx' });
    return;
  } catch (error) {
    if (!(error instanceof Error && 'code' in error && error.code === 'EEXIST'))
      throw error;
  }
  const holder = Number(readFileSync(path, 'utf8'));
  // A lock with no pid in it was left by a crash between making and writing it.
  if (
    Number.isInteger(holder) &&
    holder > 0 &&
    holder !== process.pid &&
    alive(holder)
  )
    throw new Error(`the session ${path} is open in process ${holder}`);
  writeFileSync(path, String(process.pid));
};

export const sessionFiles = ({
  directory,
  cwd,
  join,
  now,
}: {
  /** Where the live files are: a `run` bucket, never committed as they are. */
  readonly directory: string;
  /** The working directory the sessions record. */
  readonly cwd: string;
  readonly join: (...parts: readonly string[]) => string;
  /** Now, as ISO 8601 text, for a new session's header. */
  readonly now: () => string;
}): Sessions & {
  /** Where a session's live file is. */
  readonly file: (kind: SessionKind, id: string) => string;
} => {
  // Each open session with how many runs have it open: the last to release
  // it gives up the lock.
  const live = new Map<
    string,
    { readonly manager: SessionManager; holders: number }
  >();
  const file = (kind: SessionKind, id: string) =>
    join(directory, kind, `${id}${extension}`);
  const lockFile = (kind: SessionKind, id: string) =>
    join(directory, kind, `${id}${lockExtension}`);
  return {
    file,
    open: (kind, id) => {
      const path = file(kind, id);
      const open = live.get(path);
      if (open !== undefined) {
        open.holders += 1;
        return open.manager;
      }
      // A new session's file starts with its header, so Pi opens it under
      // our id and path (one it made itself would be named after its time).
      mkdirSync(dirname(path), { recursive: true });
      lock(lockFile(kind, id));
      if (!existsSync(path)) {
        const header: SessionHeader = {
          type: 'session',
          version: CURRENT_SESSION_VERSION,
          id,
          timestamp: now(),
          cwd,
        };
        writeFileSync(path, `${JSON.stringify(header)}\n`, { flag: 'wx' });
      }
      const manager = SessionManager.open(path, dirname(path), cwd);
      live.set(path, { manager, holders: 1 });
      return manager;
    },
    release: (kind, id) => {
      const path = file(kind, id);
      const open = live.get(path);
      if (open === undefined) return;
      open.holders -= 1;
      if (open.holders > 0) return;
      live.delete(path);
      rmSync(lockFile(kind, id), { force: true });
    },
  };
};
