/**
 * Approval requests the agent is waiting on. Their answers come as a hint,
 * so the agent learns by asking: on each wake, and on a schedule while any
 * is pending. What it asked is kept in the run bucket; what the answers
 * mean is pure.
 */
import { createHash } from 'node:crypto';
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Base } from '../../context/index.ts';
import { fill } from '../../prompt/fill.ts';
import { dangers } from '../browser/danger.ts';
import answeredNoteText from './answered-note.md' with { type: 'text' };
import answeredWakeText from './answered-wake.md' with { type: 'text' };
import { logStream, owner, pendingFile } from './config.ts';
import type { ApprovalsPorts } from './ports.ts';
import type { ApprovalView } from './wire.ts';

const PendingSchema = z.array(
  z.object({
    requestId: z.string(),
    danger: z.enum(dangers),
    /** When it was asked, as an ISO instant: for how long people took. */
    askedAt: z.string(),
    /** Which action it asks about, hashed (`askedKey`): asking again finds it. */
    asked: z.string().optional(),
  })
);
export type Pending = z.infer<typeof PendingSchema>[number];

/** How a request ended. */
export type Outcome = 'approved' | 'declined' | 'expired' | 'gone';

export type Answered = {
  readonly pending: Pending;
  readonly outcome: Outcome;
  /** When people answered, if they did. */
  readonly answeredAt?: string;
  readonly expiresAt?: string;
};

type Files = Pick<Base, 'disk' | 'join' | 'state'>;

const file = ({ join, state }: Pick<Base, 'join' | 'state'>): string =>
  join(state.run(owner), pendingFile);

export const readPending = async (context: Files): Promise<Pending[]> => {
  const text = await context.disk.read(file(context));
  if (text === undefined) return [];
  try {
    const parsed = PendingSchema.safeParse(JSON.parse(text));
    return parsed.success ? parsed.data : [];
  } catch {
    return [];
  }
};

const writePending = (
  context: Files,
  pending: readonly Pending[]
): Promise<void> =>
  context.disk.write(file(context), `${JSON.stringify(pending, null, 2)}\n`);

/**
 * What makes two asks one: the danger, the conversation, and the action (or,
 * without one, the question). Hashed, so the run bucket keeps no question.
 */
export const askedKey = (
  danger: string,
  channelId: string,
  action: string
): string =>
  createHash('sha256')
    .update(JSON.stringify([danger, channelId, action]))
    .digest('hex');

/** Records a request, once. */
export const addPending = async (
  context: Files,
  request: Pending
): Promise<void> =>
  writePending(context, [
    ...(await readPending(context)).filter(
      ({ requestId }) => requestId !== request.requestId
    ),
    request,
  ]);

/**
 * What the answers mean for the requests waiting on them: one that couldn't
 * be read (undefined in `answers`) keeps waiting, one the routes no longer
 * know (null) is gone.
 */
export const settle = (
  pending: readonly Pending[],
  answers: ReadonlyMap<string, ApprovalView | null>
): { readonly waiting: Pending[]; readonly answered: Answered[] } => {
  const waiting: Pending[] = [];
  const answered: Answered[] = [];
  for (const request of pending) {
    const view = answers.get(request.requestId);
    if (view === undefined) {
      waiting.push(request);
      continue;
    }
    if (view === null) {
      answered.push({ pending: request, outcome: 'gone' });
      continue;
    }
    const known = {
      pending: request,
      expiresAt: view.expiresAt,
      ...(view.answeredAt === null ? {} : { answeredAt: view.answeredAt }),
    };
    match(view.status)
      .with('open', () => waiting.push(request))
      .with('approved', () => answered.push({ ...known, outcome: 'approved' }))
      .with('declined', () => answered.push({ ...known, outcome: 'declined' }))
      .with('expired', () => answered.push({ ...known, outcome: 'expired' }))
      .exhaustive();
  }
  return { waiting, answered };
};

const outcomeText = (answer: Answered): string =>
  match(answer.outcome)
    .with(
      'approved',
      () =>
        `approved: do it with approval '${answer.pending.requestId}'${answer.expiresAt === undefined ? '' : `, before ${answer.expiresAt}`}`
    )
    .with('declined', () => "declined: don't do it")
    .with(
      'expired',
      () => 'expired unanswered: ask again only if it still matters'
    )
    .with('gone', () => 'no longer there')
    .exhaustive();

const lines = (answered: readonly Answered[]): string =>
  answered
    .map(
      (answer) =>
        `- ${answer.pending.danger} (${answer.pending.requestId}): ${outcomeText(answer)}`
    )
    .join('\n');

/** The request an answer wakes the agent with. */
export const answeredWake = (answered: readonly Answered[]): string =>
  fill(answeredWakeText, { answers: lines(answered) });

/** What a wake is told about answers it came across. */
export const answeredNote = (answered: readonly Answered[]): string =>
  fill(answeredNoteText, { answers: lines(answered) });

/** Span attributes of an answer: never the question. */
export const answeredAttributes = {
  requestId: 'approvals.request_id',
  danger: 'approvals.danger',
  outcome: 'approvals.outcome',
  latencyMs: 'approvals.latency_ms',
} as const;

/**
 * Asks about every pending request, keeps the ones still open, and polls
 * while there are any. Each answer is an `approvals.answered` span with how
 * long people took. Returns the ones answered.
 */
export const checkApprovals = async (
  context: Files &
    Pick<Base, 'log' | 'trace'> & { readonly approvals: ApprovalsPorts }
): Promise<Answered[]> => {
  const { approvals } = context;
  const pending = await readPending(context);
  if (pending.length === 0) {
    await approvals.polling.stop();
    return [];
  }
  const read = await Promise.all(
    pending.map(
      async ({
        requestId,
      }): Promise<readonly [string, ApprovalView | null] | undefined> => {
        try {
          return [requestId, (await approvals.get(requestId)) ?? null];
        } catch {
          // Unreadable now: it keeps waiting, and is asked about again.
          return undefined;
        }
      }
    )
  );
  const answers = new Map(read.filter((entry) => entry !== undefined));
  const { waiting, answered } = settle(pending, answers);
  await writePending(context, waiting);
  await (waiting.length === 0
    ? approvals.polling.stop()
    : approvals.polling.ensure());
  for (const answer of answered)
    await context.trace('approvals.answered', async (span) => {
      span.set(answeredAttributes.requestId, answer.pending.requestId);
      span.set(answeredAttributes.danger, answer.pending.danger);
      span.set(answeredAttributes.outcome, answer.outcome);
      if (answer.answeredAt !== undefined)
        span.set(
          answeredAttributes.latencyMs,
          Date.parse(answer.answeredAt) - Date.parse(answer.pending.askedAt)
        );
      await context.log.event(logStream, {
        op: 'answered',
        request: answer.pending.requestId,
        danger: answer.pending.danger,
        outcome: answer.outcome,
      });
    });
  return answered;
};
