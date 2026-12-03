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
  answeredNote,
  answeredWake,
  checkCredentialRequests,
} from '../../capabilities/secrets/requests.ts';
import { errorClass } from '../../context/log.ts';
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

/** Every wake asks too, and is told what was decided or answered since. */
export const noteAccess = async (
  { add }: Pick<Hook, 'add'>,
  context: Needs
): Promise<void> => {
  const { decided, answered } = await checked(context);
  if (decided.length > 0) add(decidedNote(decided));
  if (answered.length > 0) add(answeredNote(answered));
};

/**
 * Learning that the owner decided on an access request. The vault's event
 * is a hint at best, so the agent asks: on every wake, and on the
 * `secrets-access` schedule while anything is pending. It needs the
 * scheduler's `schedules` source.
 */
export const secretsHandlers = (clock: {
  readonly sources: { readonly schedules: Source<Fired> };
}) =>
  behavior<Needs>()
    .source({ schedules: clock.sources.schedules })
    .on((sources) => sources.schedules, pollAccess);
