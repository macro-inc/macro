import { ComputerSize } from '@service-auth/generated/schemas';
import { z } from 'zod';

const storageKey = (teamId: string) => `macro:pending-agent-invite:${teamId}`;

/** A create older than this is past resuming; its agent's row shows it. */
const PENDING_INVITE_TTL_MS = 30 * 60_000;

const refusalSchema = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('declined') }),
  z.object({ kind: z.literal('no_room') }),
  z.object({
    kind: z.literal('refused'),
    reason: z.enum([
      'invalid',
      'not_enabled',
      'on_trial',
      'unavailable',
      'in_progress',
      'repository',
      'unknown',
    ]),
  }),
]);

const pendingInviteSchema = z.object({
  teamId: z.string().min(1),
  purchaseKey: z.string().min(1),
  name: z.string(),
  size: z.enum(ComputerSize),
  /** When Add was pressed, by this clock. */
  startedAt: z.number(),
  /** The agent, once the invite answered with it. */
  agentUserId: z.string().optional(),
  /** The invite's refusal, when it came after the dialog closed. */
  refusal: refusalSchema.optional(),
});

/**
 * A create the Add dialog started and hasn't seen end, so a dialog closed or
 * a page reloaded meanwhile picks the same create up again.
 */
export type PendingAgentInvite = z.infer<typeof pendingInviteSchema>;

/**
 * The team's create still under way in this tab, if any. Kept in
 * sessionStorage, so it survives a reload; storage failures only lose it.
 */
export function readPendingInvite(
  teamId: string,
  now = Date.now()
): PendingAgentInvite | undefined {
  try {
    const raw = sessionStorage.getItem(storageKey(teamId));
    if (!raw) return undefined;
    const parsed = pendingInviteSchema.safeParse(JSON.parse(raw));
    if (!parsed.success || parsed.data.teamId !== teamId) return undefined;
    if (now - parsed.data.startedAt > PENDING_INVITE_TTL_MS) return undefined;
    return parsed.data;
  } catch {
    return undefined;
  }
}

/** Records the create, or what it has learned since. */
export function writePendingInvite(invite: PendingAgentInvite) {
  try {
    sessionStorage.setItem(storageKey(invite.teamId), JSON.stringify(invite));
  } catch {
    // Unavailable storage only loses the create across a reload.
  }
}

/** Updates the create `purchaseKey` names, if it is still the one kept. */
export function updatePendingInvite(
  teamId: string,
  purchaseKey: string,
  update: Partial<Pick<PendingAgentInvite, 'agentUserId' | 'refusal'>>
) {
  const current = readPendingInvite(teamId);
  if (current?.purchaseKey !== purchaseKey) return;
  writePendingInvite({ ...current, ...update });
}

/** Forgets the create `purchaseKey` names, once its end was seen. */
export function forgetPendingInvite(teamId: string, purchaseKey: string) {
  if (readPendingInvite(teamId)?.purchaseKey !== purchaseKey) return;
  try {
    sessionStorage.removeItem(storageKey(teamId));
  } catch {
    // Nothing to forget.
  }
}
