/**
 * The teammate's Pi session files: `<directory>/<kind>/<id>.jsonl`, written
 * by Pi as each entry ends (synchronously, so a crash keeps every finished
 * entry). This process is the only writer of each: it keeps one live
 * `SessionManager` per file, and a second open of a file it has open gets
 * the same one, never a second writer on a stale leaf.
 */
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import {
  CURRENT_SESSION_VERSION,
  type SessionHeader,
  SessionManager,
} from '@earendil-works/pi-coding-agent';
import type { SessionKind, Sessions } from '../agent/pi/index.ts';

const extension = '.jsonl';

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
  const live = new Map<string, SessionManager>();
  const file = (kind: SessionKind, id: string) =>
    join(directory, kind, `${id}${extension}`);
  return {
    file,
    open: (kind, id) => {
      const path = file(kind, id);
      const open = live.get(path);
      if (open !== undefined) return open;
      // A new session's file starts with its header, so Pi opens it under
      // our id and path (one it made itself would be named after its time).
      if (!existsSync(path)) {
        const header: SessionHeader = {
          type: 'session',
          version: CURRENT_SESSION_VERSION,
          id,
          timestamp: now(),
          cwd,
        };
        mkdirSync(dirname(path), { recursive: true });
        writeFileSync(path, `${JSON.stringify(header)}\n`, { flag: 'wx' });
      }
      const manager = SessionManager.open(path, dirname(path), cwd);
      live.set(path, manager);
      return manager;
    },
    release: (kind, id) => {
      live.delete(file(kind, id));
    },
  };
};
