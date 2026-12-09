import { z } from 'zod/v3';
import type { PeopleCache, PeopleTransport } from './host';
import { CONTACT_SYNC_UNSUPPORTED } from './sync-protocol';

const nativeScope = z
  .object({
    contactFence: z.union([z.string().uuid(), z.null()]).optional(),
    identity: z.string(),
    storageGeneration: z.string().uuid(),
  })
  .strict();
const policy5Search = z
  .object({
    cursor: z.union([z.string(), z.null()]).optional(),
    excluded: z.array(z.string()).max(500),
    limit: z.number().int().gte(1).lte(500),
    mode: z.enum(['command', 'recipient', 'mention', 'property']),
    nowMs: z.number().int(),
    query: z.string(),
    scope: nativeScope,
    senderDomain: z.union([z.string(), z.null()]).optional(),
  })
  .strict();
const policy7Search = policy5Search
  .extend({
    listPriority: z.array(z.array(z.string())).max(16).optional(),
    onlyListed: z.boolean().optional(),
  })
  .strict();
const policy5ContextUpdate = z
  .object({
    action: z.union([
      z
        .object({
          kind: z.literal('begin'),
          previousEpoch: z.union([z.string().uuid(), z.null()]).optional(),
        })
        .strict(),
      z
        .object({
          kind: z.literal('patch'),
          updates: z
            .array(
              z
                .object({
                  facts: z
                    .object({
                      directMessage: z
                        .union([
                          z
                            .object({
                              id: z.string().uuid(),
                              name: z.string(),
                              timestampMs: z.number().int(),
                            })
                            .strict(),
                          z.null(),
                        ])
                        .optional(),
                      lastInteractionMs: z
                        .union([z.number().int(), z.null()])
                        .optional(),
                      secondaryInbox: z.boolean(),
                    })
                    .strict(),
                  userId: z.string().min(1).max(1024),
                })
                .strict()
            )
            .max(500),
        })
        .strict(),
      z.object({ kind: z.literal('commit') }).strict(),
    ]),
    epoch: z.string().uuid(),
    scope: nativeScope,
  })
  .strict();

/** Policies installed native apps (iOS, Android, desktop) answer with before
 * the policy this bundle was generated for. */
export const NATIVE_LEGACY_POLICIES = [5, 6, 7, 8] as const;
type NativeLegacyPolicy = (typeof NATIVE_LEGACY_POLICIES)[number];

function nativeContract(
  policy: NativeLegacyPolicy,
  command: 'search' | 'update'
): z.ZodTypeAny {
  if (command === 'update') return policy5ContextUpdate;
  return policy >= 7 ? policy7Search : policy5Search;
}

/** Throws as a native host on `policy` (5 to 8) does when it cannot read a
 * people request: its serde structs deny unknown fields, so one extra field
 * fails the whole IPC call. The contracts are frozen copies of the generated
 * transport at those policies; never regenerate them. The request crosses IPC
 * as JSON, so fields left `undefined` are dropped first. */
export function readByNativeHost(
  policy: NativeLegacyPolicy,
  command: 'search' | 'update',
  request: unknown
): void {
  const wire: unknown = JSON.parse(JSON.stringify(request));
  const parsed = nativeContract(policy, command).safeParse(wire);
  if (!parsed.success)
    throw new Error(
      `policy ${policy} native host rejects ${command}: ${parsed.error.issues
        .map((issue) => `${issue.path.join('.')} ${issue.message}`)
        .join('; ')}`
    );
}

/** Explicit older-host capability for fixtures that do not exercise backfill. */
export const unsupportedContactSync: Pick<
  PeopleCache,
  'snapshot' | 'reconcile'
> = {
  snapshot: async () => ({ kind: 'unsupported' }),
  reconcile: async () => {
    throw new Error(CONTACT_SYNC_UNSUPPORTED);
  },
};

/** Unimplemented capabilities stay explicit when a fixture supplies only sync. */
export const unsupportedPeopleTransport: PeopleTransport = {
  ...unsupportedContactSync,
  context: async () => ({ kind: 'unsupported' }),
  search: async () => ({ kind: 'unsupported' }),
  readSql: async () => ({ kind: 'unsupported' }),
  resolveReferences: async () => ({ kind: 'unsupported' }),
  update: async () => {
    throw new Error('Unsupported context write');
  },
};
