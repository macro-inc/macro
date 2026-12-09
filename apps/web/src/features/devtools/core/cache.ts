import { z } from 'zod';

/** One queued mutation: what identifies it, never its variables or data. */
const queuedMutationSchema = z.object({
  transactionId: z.string(),
  operationName: z.string().nullable(),
  superseded: z.boolean(),
  enqueuedAtMs: z.number().nullable(),
  /** When its claim runs out; `null` while no runner holds it. */
  leaseExpiresAtMs: z.number().nullable(),
});

/** The snapshot of the `cache` source: the GraphQL cache host's state. */
export const cacheSnapshotSchema = z.object({
  /** `noop` while the app uses no cache: off, failed, paused or signed out. */
  backend: z.enum(['worker', 'tauri', 'noop']),
  ready: z.boolean(),
  disabled: z.boolean(),
  paused: z.boolean(),
  clientId: z.string().nullable(),
  /** `null`, like the two below, when the host did not answer in time. */
  revision: z.string().nullable(),
  storageGeneration: z.string().nullable(),
  queue: z.array(queuedMutationSchema).nullable(),
  /** `SyncDebugState` of `@queries/soup/sync/sync-debug`, or `null`. */
  sync: z.json(),
});

export type CacheSnapshot = z.infer<typeof cacheSnapshotSchema>;
