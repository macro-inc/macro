import { match } from 'ts-pattern';

/** What a Clone brain item shows. */
export type CloneBrainState =
  | { kind: 'idle' }
  | { kind: 'copying' }
  | { kind: 'copied'; expiresAt: number }
  | { kind: 'failed' };

const MINUTE_MS = 60_000;

/**
 * The directory the clone goes into: the agent's name, made safe for a
 * shell and a file system, then `-brain`. The repo's own name is the agent's
 * percent-encoded user id, which is no name for a directory.
 */
export function cloneDirectory(agentName: string): string {
  const slug = agentName
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
  return `${slug || 'agent'}-brain`;
}

/** The command the item copies. The URL carries the token. */
export function cloneCommand(cloneUrl: string, agentName: string): string {
  return `git clone ${cloneUrl} ${cloneDirectory(agentName)}`;
}

/** Whole minutes until `expiresAt`, rounded up; 0 once it has passed. */
export function minutesLeft(expiresAt: number, now: number): number {
  return Math.max(0, Math.ceil((expiresAt - now) / MINUTE_MS));
}

/** The state after a tick at `now`: a copied token that expired is gone. */
export function settle(state: CloneBrainState, now: number): CloneBrainState {
  return match(state)
    .with({ kind: 'copied' }, (copied) =>
      minutesLeft(copied.expiresAt, now) === 0
        ? ({ kind: 'idle' } as const)
        : copied
    )
    .otherwise(() => state);
}
