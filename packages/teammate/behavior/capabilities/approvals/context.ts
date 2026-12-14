/**
 * The approvals area's real ports: the agent's approval routes through the
 * SDK (`macro.agentApprovals`), screenshots stored as static files, and the
 * poll schedule. The only IO of the area.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { ApprovalNotFoundError, ApprovalUnusableError } from '@macro-inc/sdk';
import type { Base } from '../../context/index.ts';
import { errorClass } from '../../context/log.ts';
import { pushed } from '../../context/stream.ts';
import type { Danger } from '../browser/danger.ts';
import { readPicture } from '../chat/context.ts';
import { ensureInternal } from '../heartbeat/schedules.ts';
import { logStream, pollEvery, pollSchedule } from './config.ts';
import { addressOf, bareAddress, type ContactPorts } from './contact.ts';
import type { ApprovalAnswerHint, ApprovalsPorts } from './ports.ts';
import { type ApprovalView, ApprovalViewSchema } from './wire.ts';

/** How far back the contact check reads who mailed the agent: pages of its mailbox, newest first. */
const mailPages = 4;
const mailPageSize = 50;
/** How far back it reads who posted in a channel. */
const mostPostsRead = 200;
const postsPageSize = 50;
/** How long the team's members are read once for. */
const teamFreshMs = 5 * 60_000;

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

const nothing: AsyncIterable<ApprovalAnswerHint> = {
  [Symbol.asyncIterator]: () => ({
    next: async () => ({ done: true, value: undefined }),
  }),
};

const answeredEvent = 'agent_approvals.request.answered';

/**
 * Hints that people answered an approval card, on a stream of their own:
 * opened when the running agent first reads it; a script's process never
 * opens one.
 */
const answerHints =
  ({ macro, log, side }: Pick<Base, 'macro' | 'log' | 'side'>) =>
  (): AsyncIterable<ApprovalAnswerHint> =>
    side.kind === 'script'
      ? nothing
      : pushed<ApprovalAnswerHint>(async (emit) => {
          const connected = await macro();
          connected.events.on(answeredEvent, (event) =>
            emit({ requestId: event.metadata.requestId })
          );
          await connected.events.listen({
            filters: [{ events: [answeredEvent] }],
            onError: (error) => {
              log
                .event(logStream, {
                  op: 'stream',
                  outcome: 'error',
                  error: errorClass(error),
                })
                .catch(() => undefined);
            },
          });
        });

export const approvalsContext = (
  { macro, config, log, side }: Pick<Base, 'macro' | 'config' | 'log' | 'side'>,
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
    answers: answerHints({ macro, log, side }),
  };
  // Every chat post checks the team: read once a few minutes, not per post.
  let team:
    | { readonly read: number; readonly ids: Promise<ReadonlySet<string>> }
    | undefined;
  const teamIds = (): Promise<ReadonlySet<string>> => {
    const now = Date.now();
    if (team === undefined || now - team.read > teamFreshMs) {
      const ids = (async () => {
        try {
          const current = await (await macro()).teams.current();
          const [owner, members] = await Promise.all([
            current.owner(),
            current.members(),
          ]);
          return new Set([owner.id, ...members.map(({ user }) => user.id)]);
        } catch (error) {
          // A failed read is asked again next time.
          team = undefined;
          throw error;
        }
      })();
      team = { read: now, ids };
    }
    return team.ids;
  };
  const contact: ContactPorts = {
    team: async () => ({ ids: await teamIds() }),
    mine: async () => {
      const client = await macro();
      const [mailbox, me] = await Promise.all([
        client.agentMailbox.get(),
        client.users.me(),
      ]);
      const account = addressOf(me.id);
      return new Set([
        bareAddress(mailbox.address),
        ...(account === undefined ? [] : [account]),
      ]);
    },
    mailedMe: async () => {
      const mailbox = (await macro()).agentMailbox;
      const from = new Set<string>();
      let cursor: string | undefined;
      for (let page = 0; page < mailPages; page++) {
        const listed = await mailbox.messages({
          limit: mailPageSize,
          ...(cursor === undefined ? {} : { cursor }),
        });
        for (const message of listed.messages)
          if ((await message.direction()) === 'inbound')
            from.add(bareAddress(await message.from()));
        cursor = listed.nextCursor;
        if (cursor === undefined) break;
      }
      return from;
    },
    others: async (channelId) => {
      const client = await macro();
      const [me, participants] = await Promise.all([
        client.users.me(),
        client.channels.byId(channelId).participants(),
      ]);
      return participants
        .map(({ user_id }) => user_id)
        .filter((id) => id !== me.id);
    },
    posted: async (channelId) => {
      const authors = new Set<string>();
      let read = 0;
      for await (const message of (await macro()).channels
        .byId(channelId)
        .messages({ pageSize: postsPageSize })) {
        authors.add((await message.author()).id);
        read += 1;
        if (read >= mostPostsRead) break;
      }
      return authors;
    },
    useApproval: (requestId, danger) => useApproval(macro, requestId, danger),
  };
  return behavior<Base>().decorate({ approvals, contact });
};

export type ApprovalsContext = ContextOf<ReturnType<typeof approvalsContext>>;
