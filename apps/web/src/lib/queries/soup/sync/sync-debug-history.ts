/**
 * The sync debug view's history in browser storage (`localStorage`): the
 * signed-in user's recent sessions and streams (`SyncDebugHistory`), so the
 * view in a reloaded page, or in a tab that does not lead the sync, shows
 * what earlier sessions did. One user's at a time: recording another user's
 * sync replaces it, and signing out removes it.
 *
 * Storage may refuse or lose it (a private window, cleared site data); every
 * access swallows its failure and the view works without it.
 */
import { z } from 'zod';
import type {
  SyncDebugHistory,
  SyncDebugSessionSummary,
  SyncDebugStream,
} from './sync-debug';

const STORAGE_KEY = 'macro:cache-sync-debug';
/** Bump when the stored shape changes; an older one is dropped. */
const VERSION = 1;

const pass = z.enum(['first', 'second']);
const failureKind = z.enum([
  'busy',
  'unsupported',
  'aborted',
  'http',
  'stream',
  'stalled',
  'write',
]);

const passEnd = z.object({
  at: z.number(),
  outcome: z.union([
    z.enum(['complete', 'interrupted', 'fallback', 'no_pages', 'defect']),
    failureKind,
  ]),
});

const pagedReason = z.union([
  z.object({
    fallback: z.enum([
      'flag_off',
      'host_unsupported',
      'repeated_stops',
      'busy_too_long',
      'defect',
    ]),
  }),
  z.object({ fallback: z.literal('server_refused'), status: z.number() }),
]);

const session = z.object({
  number: z.number(),
  tab: z.string(),
  startedAt: z.number(),
  mode: z.enum(['streamed', 'paged']),
  calendar: z.boolean(),
  pagedReason: pagedReason.optional(),
  session: z.string().optional(),
  passes: z.object({
    first: z
      .object({ startedAt: z.number(), ended: passEnd.optional() })
      .optional(),
    second: z
      .object({ startedAt: z.number(), ended: passEnd.optional() })
      .optional(),
  }),
  syncedAt: z.number().optional(),
  interruptedAt: z.number().optional(),
}) satisfies z.ZodType<SyncDebugSessionSummary>;

const stream = z.object({
  session: z.number(),
  pass,
  index: z.number(),
  endedAt: z.number(),
  durationMs: z.number(),
  outcome: z.union([z.enum(['complete', 'maxPages', 'deadline']), failureKind]),
  stop: z.enum(['timebox', 'interrupt', 'host']).optional(),
  status: z.number().optional(),
  failureClass: z.string().optional(),
  written: z
    .object({
      bytes: z.number(),
      pages: z.number(),
      items: z.number(),
      lanes: z.number(),
    })
    .optional(),
  failedLanes: z.number(),
}) satisfies z.ZodType<SyncDebugStream>;

const stored = z.object({
  version: z.literal(VERSION),
  user: z.string(),
  sessions: z.array(session),
  streams: z.array(stream),
});

/** `user`'s stored history, or `undefined` when storage holds none for
 * them (another user's, an older shape, or no storage). Never throws. */
export function readSyncDebugHistory(
  user: string
): SyncDebugHistory | undefined {
  try {
    const text = localStorage.getItem(STORAGE_KEY);
    if (text === null) return undefined;
    const parsed = stored.safeParse(JSON.parse(text));
    if (!parsed.success || parsed.data.user !== user) return undefined;
    return { sessions: parsed.data.sessions, streams: parsed.data.streams };
  } catch {
    return undefined;
  }
}

/** Stores `history` as `user`'s, replacing whatever was stored. Never
 * throws. */
export function writeSyncDebugHistory(
  user: string,
  history: SyncDebugHistory
): void {
  try {
    const value: z.infer<typeof stored> = {
      version: VERSION,
      user,
      ...history,
    };
    localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
  } catch {
    // Storage is full or unavailable: the view shows this page's sessions.
  }
}

/** Removes the stored history. Never throws. */
export function removeSyncDebugHistory(): void {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch {
    // Nothing stored can be read back either.
  }
}
