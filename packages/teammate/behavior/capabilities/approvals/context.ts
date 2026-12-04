/**
 * The approvals area's real ports: the agent's approval routes through the
 * SDK (`macro.agentApprovals`), screenshots stored as static files, and the
 * poll schedule. The only IO of the area.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { ApprovalNotFoundError, ApprovalUnusableError } from '@macro-inc/sdk';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import type { Base } from '../../context/index.ts';
import type { Danger } from '../browser/danger.ts';
import { readPicture } from '../chat/context.ts';
import { ensureInternal } from '../heartbeat/schedules.ts';
import { pollEvery, pollSchedule } from './config.ts';
import type { ApprovalsPorts } from './ports.ts';
import { type ApprovalView, ApprovalViewSchema } from './wire.ts';

/** A request the routes answered, as the area reads it. */
const viewOf = (request: {
  readonly id: string;
  readonly status?: string;
  readonly danger?: string;
  readonly expiresAt?: string;
  readonly answeredAt?: string | null;
}): ApprovalView =>
  ApprovalViewSchema.parse({
    requestId: request.id,
    status: request.status,
    danger: request.danger,
    expiresAt: request.expiresAt,
    answeredAt: request.answeredAt ?? null,
  });

/** Uses up an approval for one action: false when the routes refuse it; any other failure throws. */
export const useApproval = async (
  macro: Base['macro'],
  requestId: string,
  danger: Danger
): Promise<boolean> => {
  try {
    await (await macro()).agentApprovals.byId(requestId).use(danger);
    return true;
  } catch (error) {
    if (
      error instanceof ApprovalUnusableError ||
      error instanceof ApprovalNotFoundError
    )
      return false;
    throw error;
  }
};

export const approvalsContext = (
  { macro, config }: Pick<Base, 'macro' | 'config'>,
  schedules: Pick<Schedules, 'set' | 'list' | 'remove' | 'pause'>
) => {
  const approvals: ApprovalsPorts = {
    ask: async ({ channelId, danger, question, screenshot }) => {
      const client = await macro();
      const request = await client.agentApprovals.request({
        channel: client.channels.byId(channelId),
        danger,
        purpose: question,
        ...(screenshot === null ? {} : { screenshot }),
      });
      return viewOf(request);
    },
    get: async (requestId) => {
      try {
        return viewOf(
          await (await macro()).agentApprovals.byId(requestId).get()
        );
      } catch (error) {
        if (error instanceof ApprovalNotFoundError) return undefined;
        throw error;
      }
    },
    use: (requestId, danger) => useApproval(macro, requestId, danger),
    store: async ({ path, width, height }) => {
      const image = await (await macro()).images.upload(
        await readPicture(path),
        { fileName: 'screenshot.png', contentType: 'image/png', width, height }
      );
      return { fileId: image.id, width, height };
    },
    ownerChannel: async () => {
      const client = await macro();
      return (await client.channels.dm(client.users.byId(config.owner))).id;
    },
    polling: {
      ensure: () =>
        ensureInternal(schedules, pollSchedule, {
          every: pollEvery,
          why: 'Asks whether people answered the approvals the agent asked for.',
        }),
      stop: async () => {
        if ((await schedules.list()).some(({ name }) => name === pollSchedule))
          await schedules.remove(pollSchedule);
      },
    },
  };
  return behavior<Base>().decorate({ approvals });
};

export type ApprovalsContext = ContextOf<ReturnType<typeof approvalsContext>>;
