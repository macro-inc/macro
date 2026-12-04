import { err, ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { PasswordItem } from '../../passwords/core/types';
import type {
  AgentRequestsContext,
  RequestFailure,
} from '../context/agent-requests-context';
import type { CredentialRequestState } from '../core/request';

/** How the fake server answers: share, send for review, or refuse. */
export type FakeAnswer = 'share' | 'review' | 'forbidden';

/** What the card asked of the fake app, ids and kinds only. */
export type FakeCalls = {
  answers: { requestId: string; itemId: string }[];
  declines: string[];
  created: { operationId: string; kind: string; name: string }[];
  failures: string[];
};

/**
 * An app for request cards with no backend: request states and a vault in
 * memory, answered the way `answerAs` says. `viewer` is who answers.
 */
export function createFakeAgentRequestsContext(options: {
  states: CredentialRequestState[];
  items: PasswordItem[];
  answerAs: FakeAnswer;
  viewer: string;
  names: Record<string, string>;
  now: number;
}): { context: AgentRequestsContext; calls: FakeCalls } {
  const [states, setStates] = createStore<
    Record<string, CredentialRequestState>
  >(
    Object.fromEntries(options.states.map((state) => [state.requestId, state]))
  );
  const [items, setItems] = createSignal(options.items);
  const calls: FakeCalls = {
    answers: [],
    declines: [],
    created: [],
    failures: [],
  };
  const settle = (
    requestId: string,
    change: Partial<CredentialRequestState>
  ) => {
    const current = states[requestId];
    if (!current) return err<CredentialRequestState, RequestFailure>('gone');
    setStates(requestId, change);
    return ok<CredentialRequestState, RequestFailure>(states[requestId]);
  };
  const answeredAt = new Date(options.now).toISOString();
  const context: AgentRequestsContext = {
    createRequestState: (requestId) => () => {
      const state = states[requestId()];
      return state ? { t: 'ready', value: state } : { t: 'failed' };
    },
    createVaultItems: () => () => ({ t: 'ready', value: items() }),
    async answer(requestId, itemId) {
      calls.answers.push({ requestId, itemId });
      if (options.answerAs === 'forbidden') return err('forbidden');
      return settle(
        requestId,
        options.answerAs === 'share'
          ? {
              status: 'answered',
              itemId,
              answeredBy: options.viewer,
              answeredAt,
              canAnswer: false,
            }
          : { status: 'pending_review', canAnswer: false }
      );
    },
    async decline(requestId) {
      calls.declines.push(requestId);
      return settle(requestId, {
        status: 'declined',
        answeredBy: options.viewer,
        answeredAt,
        canAnswer: false,
      });
    },
    async createItem(draft, operationId) {
      calls.created.push({ operationId, kind: draft.kind, name: draft.name });
      const id = `created-${operationId}`;
      setItems((current) => [
        ...current,
        {
          id,
          teamId: 'fixture-team',
          name: draft.name,
          kind: draft.kind,
          url: draft.url || null,
          folderId: null,
          favorite: false,
          version: 1,
          hasTotp: false,
          shared: false,
          shareCount: 0,
          sharedWithTeam: !draft.private,
          canManage: true,
          canEdit: true,
          credentialUse: null,
          cardBrand: null,
          createdAt: answeredAt,
          updatedAt: answeredAt,
          lastUsedAt: null,
        },
      ]);
      return ok({ id, name: draft.name });
    },
    setTotp: async () => ok(undefined),
    loadLogo: async () => undefined,
    displayName: (userId) => options.names[userId] ?? 'Someone',
    agentFace: (userId) => (
      <span class="flex size-full items-center justify-center rounded-full bg-accent text-sm font-semibold text-panel">
        {(options.names[userId] ?? '?').slice(0, 1)}
      </span>
    ),
    showFailure: (message) => {
      calls.failures.push(message);
    },
    now: () => options.now,
  };
  return { context, calls };
}
