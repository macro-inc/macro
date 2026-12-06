import { t } from '@app/lib/i18n';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  AgentRequestsContext,
  RequestFailure,
} from '../context/agent-requests-context';
import {
  type CredentialRequestEvent,
  type RequestCardState,
  requestCardState,
  untilExpiry,
} from '../core/request';
import { answeredByText, waitingForText } from './names';

/** How an answer went, for the picker or form that sent it. */
export type AnswerOutcome = 'shared' | 'sent_for_review' | RequestFailure;

/**
 * One request card: its state for the viewer, with the expiry applied the
 * moment it passes, and the answers. A failed answer leaves the card as it
 * was and says why.
 */
export function createRequestCard(
  context: Pick<
    AgentRequestsContext,
    | 'createRequestState'
    | 'createItemName'
    | 'answer'
    | 'decline'
    | 'showFailure'
    | 'displayName'
    | 'now'
  >,
  request: Accessor<CredentialRequestEvent>
) {
  const live = context.createRequestState(() => request().requestId);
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

  const state = (): RequestCardState => {
    const read = live();
    if (read.t === 'loading') return requestCardState('loading', now());
    if (read.t === 'failed') return requestCardState('unavailable', now());
    return requestCardState(read.value, now());
  };
  const [busy, setBusy] = createSignal(false);

  function failed(failure: RequestFailure) {
    context.showFailure(
      match(failure)
        .with('forbidden', () => t('agentRequests.answerForbidden'))
        .with('conflict', () => t('agentRequests.answerSettled'))
        .with('gone', 'failed', () => t('agentRequests.answerFailed'))
        .exhaustive()
    );
  }

  async function answer(itemId: string): Promise<AnswerOutcome> {
    setBusy(true);
    const result = await context.answer(request().requestId, itemId);
    setBusy(false);
    if (result.isErr()) {
      failed(result.error);
      return result.error;
    }
    return result.value.status === 'pending_review'
      ? 'sent_for_review'
      : 'shared';
  }

  async function decline() {
    setBusy(true);
    const result = await context.decline(request().requestId);
    setBusy(false);
    if (result.isErr()) failed(result.error);
  }

  // The answering item's name comes from the viewer's vault, read only
  // once the request is answered with an item.
  const itemName = context.createItemName(() => {
    const current = state();
    return current.t === 'answered' ? current.itemId : null;
  });
  const answeredByName = () => {
    const current = state();
    return answeredByText(
      current.t === 'answered' || current.t === 'declined' ? current.by : null,
      context.displayName
    );
  };
  const waitingFor = () =>
    waitingForText(request().addressedTo, context.displayName);

  return {
    state,
    busy,
    answer,
    decline,
    agentName: () => context.displayName(request().agentUserId),
    itemName,
    answeredByName,
    waitingFor,
  };
}

export type RequestCard = ReturnType<typeof createRequestCard>;
