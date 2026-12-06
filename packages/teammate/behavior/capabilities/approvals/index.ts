/**
 * Approvals: asking people for a yes before a dangerous action
 * (`browser/danger.ts`). `confirmWithPeople` puts an approval card in a
 * conversation (the owner's DM unless it names a channel) with the question,
 * the danger and a screenshot of what the agent would do. People answer on
 * the card; the agent is woken with the answer and does the step again
 * with the request's id as its `approval`, which works once.
 */
import { behavior } from '@macro-inc/muppet/core/behavior';
import { module } from '@macro-inc/muppet/core/capability';
import type { Base } from '../../context/index.ts';
import { type Danger, dangers, dangerWords } from '../browser/danger.ts';
import type { Receipts } from '../chat/receipts.ts';
import { logStream, mostQuestion } from './config.ts';
import { addPending } from './pending.ts';
import type { ApprovalsPorts } from './ports.ts';
import type { ApprovalStatus } from './wire.ts';

export type { ApprovalsPorts } from './ports.ts';

/** The parts of the context the approvals functions read. */
export type Needs = {
  readonly approvals: ApprovalsPorts;
  /** The wake's receipts: a card is said in its conversation like a post. */
  readonly receipts: Pick<Receipts, 'record'>;
} & Pick<Base, 'disk' | 'join' | 'state' | 'log' | 'trace' | 'clock'>;

/** A screenshot from the browser's `screenshot`. */
type Shown = {
  readonly path: string;
  readonly width: number;
  readonly height: number;
};

/** What `confirmWithPeople` started. */
export type Asked = {
  /** The request's id: the `approval` of the step, once they approve. */
  readonly requestId: string;
  readonly status: ApprovalStatus;
  readonly expiresAt: string;
};

/** The span attributes of an ask: never the question. */
export const askAttributes = {
  requestId: 'approvals.request_id',
  danger: 'approvals.danger',
  screenshot: 'approvals.screenshot',
  status: 'approvals.status',
  channel: 'approvals.channel',
} as const;

const isDanger = (value: string): value is Danger =>
  dangers.some((danger) => danger === value);

/**
 * Asks people to approve one dangerous action, on a card in a conversation:
 * your owner's DM, or `channelId`'s. `question` says what you would do and
 * why, in a sentence or two; `danger` is the one the refusal named
 * (`payment`, `send_money`, `delete_data`, `irreversible_submit`,
 * `share_secret`, `post_publicly`, `accept_terms`, or `contact_outsider`
 * from a send); `screenshot` (from the browser's `screenshot`, of the
 * element or page) shows them what you see, and a send needs none.
 * Returns at once with the request's id: you are woken when they answer.
 * When approved, do the same step again with `approval: requestId`.
 */
export const confirmWithPeople = async (
  needs: Needs,
  {
    question,
    danger,
    screenshot,
    channelId,
  }: {
    readonly question: string;
    readonly danger: Danger;
    readonly screenshot?: Shown;
    readonly channelId?: string;
  }
): Promise<Asked> => {
  const asked = question.trim();
  if (asked === '') throw new Error('question: empty');
  if (asked.length > mostQuestion)
    throw new Error(`question: at most ${mostQuestion} characters`);
  if (!isDanger(danger))
    throw new Error(`danger: one of ${dangers.join(', ')}`);
  const { approvals } = needs;
  return needs.trace('approvals.ask', async (span) => {
    span.set(askAttributes.danger, danger);
    span.set(askAttributes.screenshot, screenshot !== undefined);
    span.set(
      askAttributes.channel,
      channelId === undefined ? 'owner' : 'named'
    );
    const [where, stored] = await Promise.all([
      channelId ?? approvals.ownerChannel(),
      screenshot === undefined ? null : approvals.store(screenshot),
    ]);
    const view = await approvals.ask({
      channelId: where,
      danger,
      question: asked,
      screenshot: stored,
    });
    span.set(askAttributes.requestId, view.requestId);
    span.set(askAttributes.status, view.status);
    // The card reached the conversation: the wake that asked it said
    // something there, as a post would (a mail run that asked its owner
    // gets no second line about the same mail).
    await needs.receipts.record({
      kind: 'approval',
      channelId: where,
      messageId: view.requestId,
    });
    if (view.status === 'open') {
      await addPending(needs, {
        requestId: view.requestId,
        danger,
        askedAt: needs.clock.now().toString(),
      });
      await approvals.polling.ensure();
    }
    await needs.log.event(logStream, {
      op: 'asked',
      request: view.requestId,
      danger,
      status: view.status,
    });
    return {
      requestId: view.requestId,
      status: view.status,
      expiresAt: view.expiresAt,
    };
  });
};

/** Where a request stands: `open`, `approved`, `declined` or `expired`. */
export const approvalStatus = async (
  { approvals }: Needs,
  { requestId }: { readonly requestId: string }
): Promise<Asked> => {
  const view = await approvals.get(requestId);
  if (view === undefined) throw new Error(`no approval request ${requestId}`);
  return {
    requestId: view.requestId,
    status: view.status,
    expiresAt: view.expiresAt,
  };
};

export const approvalsModule = module({
  name: 'approvals',
  summary:
    'Ask people for a yes before a dangerous action, with a screenshot: confirmWithPeople, approvalStatus.',
  docs: [
    `You never take a dangerous action without a person's yes: ${dangers.map(dangerWords).join(', ')}. Your browser refuses such a step and names its danger.`,
    "Then take a screenshot of what you would do (the button or the form), and confirmWithPeople({ question, danger, screenshot }): a card in your owner's DM (or channelId) asks them. It returns at once; you are woken when they answer. Approved: do the same step again with `approval: requestId`, which works once and for that danger only. Declined or expired: don't, and tell whoever was waiting.",
  ].join('\n\n'),
  file: import.meta.path,
  functions: { confirmWithPeople, approvalStatus },
});

export const approvalsCapabilities =
  behavior<Needs>().capability(approvalsModule);
