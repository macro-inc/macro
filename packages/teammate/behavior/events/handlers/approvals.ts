import type { Wake } from '@macro-inc/muppet/core/behavior';
import { behavior } from '@macro-inc/muppet/core/behavior';
import type { Source } from '@macro-inc/muppet/core/event';
import type { Fired } from '@macro-inc/muppet/utilities/schedules';
import {
  logStream,
  pollSchedule,
} from '../../capabilities/approvals/config.ts';
import type { Needs } from '../../capabilities/approvals/index.ts';
import {
  answeredNote,
  answeredWake,
  checkApprovals,
} from '../../capabilities/approvals/pending.ts';
import type { ApprovalAnswerHint } from '../../capabilities/approvals/ports.ts';
import { errorClass } from '../../context/log.ts';
import type { approvalsSources } from '../sources/approvals.ts';
import type { Hook } from './prompt.ts';

/** Asks about pending requests, logging (never throwing) when they can't be read. */
const checked = async (context: Needs) => {
  try {
    return await checkApprovals(context);
  } catch (error) {
    await context.log.event(logStream, {
      op: 'check',
      outcome: 'check failed',
      error: errorClass(error),
    });
    return [];
  }
};

/** The poll schedule fired: an answer wakes the agent, once, with what people said. */
export const pollApprovals = async (
  fired: Fired,
  context: Needs & { readonly wake: Wake }
): Promise<void> => {
  if (fired.name !== pollSchedule) return;
  const answered = await checked(context);
  if (answered.length === 0) return;
  // The firing doesn't wait on the agent's work.
  void context.wake(answeredWake(answered));
};

/** A person answered an approval card: ask storage and wake the agent immediately. */
export const answeredApprovalHint = async (
  _hint: ApprovalAnswerHint,
  context: Needs & { readonly wake: Wake }
): Promise<void> => {
  const answered = await checked(context);
  if (answered.length === 0) return;
  void context.wake(answeredWake(answered));
};

/** Every wake asks too, and is told what was answered since. */
export const noteApprovals = async (
  { add }: Pick<Hook, 'add'>,
  context: Needs
): Promise<void> => {
  const answered = await checked(context);
  if (answered.length > 0) add(answeredNote(answered));
};

/**
 * Learning that people answered an approval request. The answer's event is
 * a hint at best, so the agent asks: on every wake, on the
 * `approvals-answers` schedule while anything is pending, and immediately
 * when an answer hint arrives on SSE.
 */
export const approvalsHandlers = (
  clock: {
    readonly sources: { readonly schedules: Source<Fired> };
  },
  events: ReturnType<typeof approvalsSources>
) =>
  behavior<Needs>()
    .use(events)
    .source({ schedules: clock.sources.schedules })
    .on((sources) => sources.schedules, pollApprovals)
    .on((sources) => sources.approvalAnswers, answeredApprovalHint);
