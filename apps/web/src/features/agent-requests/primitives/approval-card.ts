import { t } from '@app/lib/i18n';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  AgentRequestsContext,
  RequestFailure,
} from '../context/agent-requests-context';
import { type ApprovalCardState, approvalCardState } from '../core/approval';
import { type ApprovalRequestEvent, untilExpiry } from '../core/request';
import { answeredByText, waitingForText } from './names';

/**
 * One approval card: its state for the viewer, with the expiry applied the
 * moment it passes, and the two answers. A failed answer leaves the card as
 * it was and says why.
 */
export function createApprovalCard(
  context: Pick<
    AgentRequestsContext,
    | 'createApprovalState'
    | 'approve'
    | 'declineApproval'
    | 'showFailure'
    | 'displayName'
    | 'now'
  >,
  request: Accessor<ApprovalRequestEvent>
) {
  const live = context.createApprovalState(() => request().requestId);
  const [now, setNow] = createSignal(context.now());
  const current = () => {
    const read = live();
    return read.t === 'ready' ? read.value : undefined;
  };

  // Turn an open card to expired when its time runs out.
  createEffect(() => {
    const remaining = untilExpiry(current(), now());
    if (remaining === undefined) return;
    const timer = setTimeout(() => setNow(context.now()), remaining);
    onCleanup(() => clearTimeout(timer));
  });

  const state = (): ApprovalCardState => {
    const read = live();
    if (read.t === 'loading') return approvalCardState('loading', now());
    if (read.t === 'failed') return approvalCardState('unavailable', now());
    return approvalCardState(read.value, now());
  };
  const [busy, setBusy] = createSignal(false);

  function failed(failure: RequestFailure) {
    context.showFailure(
      match(failure)
        .with('forbidden', () => t('agentRequests.approvalForbidden'))
        .with('conflict', () => t('agentRequests.approvalSettled'))
        .with('gone', 'failed', () => t('agentRequests.answerFailed'))
        .exhaustive()
    );
  }

  async function answer(
    send: (requestId: string) => ReturnType<AgentRequestsContext['approve']>
  ) {
    setBusy(true);
    const result = await send(request().requestId);
    setBusy(false);
    if (result.isErr()) failed(result.error);
  }

  const answeredByName = () => {
    const current = state();
    return answeredByText(
      current.t === 'approved' || current.t === 'declined' ? current.by : null,
      context.displayName
    );
  };
  const waitingFor = () =>
    waitingForText(request().addressedTo, context.displayName);

  return {
    state,
    busy,
    approve: () => answer(context.approve),
    decline: () => answer(context.declineApproval),
    agentName: () => context.displayName(request().agentUserId),
    answeredByName,
    waitingFor,
  };
}

export type ApprovalCard = ReturnType<typeof createApprovalCard>;
