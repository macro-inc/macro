import type { Woke } from '@macro-inc/muppet/core/agent';
import type { Wake } from '@macro-inc/muppet/core/behavior';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import type { Wakes } from '../../agent/wakes.ts';
import type { Chat } from '../../capabilities/chat/macro.ts';
import { deliveryIn, type Receipts } from '../../capabilities/chat/receipts.ts';
import {
  checkAccessRequests,
  decidedNote,
  decidedWake,
  keepPolling,
} from '../../capabilities/secrets/access.ts';
import { logStream, pollSchedule } from '../../capabilities/secrets/config.ts';
import type { Needs } from '../../capabilities/secrets/index.ts';
import type { AnswerHint } from '../../capabilities/secrets/ports.ts';
import {
  answeredWake,
  checkCredentialRequests,
  type Ended,
  endedNotice,
} from '../../capabilities/secrets/requests.ts';
import { errorClass } from '../../context/log.ts';
import { trackMaintenanceTask } from '../../context/runtime-maintenance.ts';
import type { secretsSources } from '../sources/secrets.ts';
import type { Hook } from './prompt.ts';

/** Logs a check the vault couldn't answer; it never throws. */
const failed =
  (context: Needs, op: string) =>
  async (error: unknown): Promise<never[]> => {
    await context.log.event(logStream, {
      op,
      outcome: 'check failed',
      error: errorClass(error),
    });
    return [];
  };

/**
 * Asks about pending access requests and open request cards, then polls
 * while any still waits. Logs, never throws, when the vault can't be asked.
 */
const checked = async (context: Needs) => {
  const [decided, answered] = await Promise.all([
    checkAccessRequests(context).catch(failed(context, 'access')),
    checkCredentialRequests(context).catch(
      failed(context, 'credential_request')
    ),
  ]);
  await keepPolling(context).catch(failed(context, 'polling'));
  return { decided, answered };
};

/** What waking the agent for requests that ended uses: the wake, and what it posted. */
export type Following = Needs & {
  readonly wake: Wake;
  readonly chat: Pick<Chat, 'send'>;
  readonly receipts: Pick<Receipts, 'of' | 'clear'>;
  readonly wakes: Pick<Wakes, 'of'>;
};

/**
 * Wakes the agent, once, with `request` and the requests that ended, then
 * makes sure each conversation a card is in hears what came of it: one the
 * wake posted nothing in gets a plain notice of the outcome. It doesn't
 * wait on the agent's work: `payload` (the event that woke it) finds the
 * wake's receipts once it ends.
 */
const wakeAndTell = (
  payload: object,
  request: string,
  ended: readonly Ended[],
  context: Following
): void => {
  void trackMaintenanceTask(async () => {
    const woke = await context
      .wake(request)
      .catch(
        (error: unknown): Woke => ({ kind: 'failed', error: String(error) })
      );
    if (ended.length === 0) return;
    const wakeId = context.wakes.of(payload);
    const sent = wakeId === undefined ? [] : await context.receipts.of(wakeId);
    if (wakeId !== undefined) await context.receipts.clear(wakeId);
    const channels = [...new Set(ended.map(({ asked }) => asked.channelId))];
    for (const channelId of channels) {
      if (deliveryIn(sent, channelId) === 'posted') continue;
      await context.chat.send(
        channelId,
        endedNotice(ended.filter(({ asked }) => asked.channelId === channelId))
      );
      await context.log.event(logStream, {
        op: 'credential_request',
        outcome: 'told',
        wake: wakeId,
        woke: woke.kind,
      });
    }
  }).catch(failed(context, 'credential_request_follow_up'));
};

/** The poll schedule fired: a decision or an answer wakes the agent, once, with what came of it. */
export const pollAccess = async (
  fired: Fired,
  context: Following
): Promise<void> => {
  if (fired.name !== pollSchedule) return;
  const { decided, answered } = await checked(context);
  const request = [
    ...(decided.length === 0 ? [] : [decidedWake(decided)]),
    ...(answered.length === 0 ? [] : [answeredWake(answered)]),
  ].join('\n\n');
  if (request === '') return;
  wakeAndTell(fired, request, answered, context);
};

/**
 * The vault's hint that a person answered/declined a request card or resolved
 * an access request: ask the vault and wake the agent immediately rather than
 * waiting for the next 5-minute poll.
 */
export const answeredHint = async (
  hint: AnswerHint,
  context: Following
): Promise<void> => {
  if (hint.kind === 'access_request') {
    const decided = await checkAccessRequests(context).catch(
      failed(context, 'access')
    );
    await keepPolling(context).catch(failed(context, 'polling'));
    if (decided.length === 0) return;
    wakeAndTell(hint, decidedWake(decided), [], context);
    return;
  }
  const answered = await checkCredentialRequests(context).catch(
    failed(context, 'credential_request')
  );
  await keepPolling(context).catch(failed(context, 'polling'));
  if (answered.length === 0) return;
  wakeAndTell(hint, answeredWake(answered), answered, context);
};

/**
 * Every wake asks about access requests too, and is told what was decided
 * since. Request cards are left to their own wakes: a note in a wake about
 * something else is easily passed over, and nobody hears back.
 */
export const noteAccess = async (
  { add }: Pick<Hook, 'add'>,
  context: Needs
): Promise<void> => {
  const decided = await checkAccessRequests(context).catch(
    failed(context, 'access')
  );
  await keepPolling(context).catch(failed(context, 'polling'));
  if (decided.length > 0) add(decidedNote(decided));
};

/**
 * Learning that the owner decided on an access request, or that people
 * answered a request card. The vault's events are hints at best, so the
 * agent asks: on the `secrets-access` schedule while anything is pending,
 * on every wake for access requests, and when a card's hint arrives. It
 * needs the scheduler's `schedules` source and the area's own.
 */
export const secretsHandlers = (
  clock: {
    readonly sources: { readonly schedules: Source<Fired> };
  },
  events: ReturnType<typeof secretsSources>
) =>
  behavior<Omit<Following, 'wake'>>()
    .use(events)
    .source({ schedules: clock.sources.schedules })
    .on((sources) => sources.schedules, pollAccess)
    .on((sources) => sources.answers, answeredHint);
