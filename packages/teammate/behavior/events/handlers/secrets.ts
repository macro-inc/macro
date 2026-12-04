import type { Wake } from '@macro-inc/muppet/core/behavior';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import {
  checkAccessRequests,
  decidedNote,
  decidedWake,
  keepPolling,
} from '../../capabilities/secrets/access.ts';
import { logStream, pollSchedule } from '../../capabilities/secrets/config.ts';
import type { Needs } from '../../capabilities/secrets/index.ts';
import {
  answeredWake,
  checkCredentialRequests,
} from '../../capabilities/secrets/requests.ts';
import { errorClass } from '../../context/log.ts';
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

/** The poll schedule fired: a decision or an answer wakes the agent, once, with what came of it. */
export const pollAccess = async (
  fired: Fired,
  context: Needs & { readonly wake: Wake }
): Promise<void> => {
  if (fired.name !== pollSchedule) return;
  const { decided, answered } = await checked(context);
  const request = [
    ...(decided.length === 0 ? [] : [decidedWake(decided)]),
    ...(answered.length === 0 ? [] : [answeredWake(answered)]),
  ].join('\n\n');
  if (request === '') return;
  // The firing doesn't wait on the agent's work.
  void context.wake(request);
};

/**
 * The vault's hint that a person answered or declined a request card: ask
 * the vault, and wake the agent with what came of it, at once rather than at
 * the next poll.
 */
export const answeredHint = async (
  _requestId: string,
  context: Needs & { readonly wake: Wake }
): Promise<void> => {
  const answered = await checkCredentialRequests(context).catch(
    failed(context, 'credential_request')
  );
  await keepPolling(context).catch(failed(context, 'polling'));
  if (answered.length === 0) return;
  void context.wake(answeredWake(answered));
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
  behavior<Needs>()
    .use(events)
    .source({ schedules: clock.sources.schedules })
    .on((sources) => sources.schedules, pollAccess)
    .on((sources) => sources.answers, answeredHint);
