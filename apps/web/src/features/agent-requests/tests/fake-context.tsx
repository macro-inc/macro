import { err, ok } from 'neverthrow';
import { createMemo, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import type {
  AgentRequestsContext,
  Read,
  RequestFailure,
} from '../context/agent-requests-context';
import type { ApprovalRequestState } from '../core/approval';
import {
  type CredentialRequestState,
  PICKER_LIMIT,
  type VaultPickerItem,
  type VaultPickerPage,
  type VaultPickerQuery,
} from '../core/request';

/** How the fake server answers: share, send for review, or refuse. */
export type FakeAnswer = 'share' | 'review' | 'forbidden';

/** What the card asked of the fake app, ids and kinds only. */
export type FakeCalls = {
  answers: { requestId: string; itemId: string }[];
  declines: string[];
  created: { operationId: string; kind: string; name: string }[];
  approvals: string[];
  approvalDeclines: string[];
  failures: string[];
  /** Each vault read the picker made. */
  pickerQueries: VaultPickerQuery[];
};

/**
 * The vault's answer to a picker read: the kind's items by name, those whose
 * name or site contains the search first, as the server ranks them.
 */
function fakePickerPage(items: VaultPickerItem[], query: VaultPickerQuery) {
  const search = query.search.toLowerCase();
  const contains = (item: VaultPickerItem) =>
    search !== '' &&
    `${item.name} ${item.url ?? ''}`.toLowerCase().includes(search);
  const ofKind = items
    .filter((item) => item.kind === query.kind)
    .sort((left, right) => left.name.localeCompare(right.name));
  const ranked = [
    ...ofKind.filter(contains),
    ...ofKind.filter((item) => !contains(item)),
  ];
  return {
    items: ranked.slice(0, PICKER_LIMIT),
    more: ranked.length > PICKER_LIMIT,
  };
}

/**
 * An app for request cards with no backend: request states and a vault in
 * memory, answered the way `answerAs` says. `viewer` is who answers.
 */
export function createFakeAgentRequestsContext(options: {
  states: CredentialRequestState[];
  approvals?: ApprovalRequestState[];
  /** Where a screenshot's file id loads from. */
  screenshots?: Record<string, string>;
  items: VaultPickerItem[];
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
  const [approvals, setApprovals] = createStore<
    Record<string, ApprovalRequestState>
  >(
    Object.fromEntries(
      (options.approvals ?? []).map((state) => [state.requestId, state])
    )
  );
  const [items, setItems] = createSignal(options.items);
  const calls: FakeCalls = {
    answers: [],
    declines: [],
    created: [],
    approvals: [],
    approvalDeclines: [],
    failures: [],
    pickerQueries: [],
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
  const settleApproval = (
    requestId: string,
    status: 'approved' | 'declined'
  ) => {
    if (options.answerAs === 'forbidden')
      return err<ApprovalRequestState, RequestFailure>('forbidden');
    if (!approvals[requestId])
      return err<ApprovalRequestState, RequestFailure>('gone');
    setApprovals(requestId, {
      status,
      answeredBy: options.viewer,
      answeredAt,
      canAnswer: false,
    });
    return ok<ApprovalRequestState, RequestFailure>(approvals[requestId]);
  };
  const context: AgentRequestsContext = {
    createRequestState: (requestId) => () => {
      const state = states[requestId()];
      return state ? { t: 'ready', value: state } : { t: 'failed' };
    },
    createPickerItems: (query) =>
      createMemo((): Read<VaultPickerPage> => {
        const current = query();
        if (!current) return { t: 'loading' };
        calls.pickerQueries.push(current);
        return { t: 'ready', value: fakePickerPage(items(), current) };
      }),
    createItemName: (itemId) => () =>
      items().find((item) => item.id === itemId())?.name,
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
          name: draft.name,
          kind: draft.kind,
          url: draft.url || null,
          favorite: false,
          creatorId: options.viewer,
          canGrantToAgent: true,
        },
      ]);
      return ok({ id, name: draft.name });
    },
    createApprovalState: (requestId) => () => {
      const state = approvals[requestId()];
      return state ? { t: 'ready', value: state } : { t: 'failed' };
    },
    async approve(requestId) {
      calls.approvals.push(requestId);
      return settleApproval(requestId, 'approved');
    },
    async declineApproval(requestId) {
      calls.approvalDeclines.push(requestId);
      return settleApproval(requestId, 'declined');
    },
    screenshotUrl: (fileId) => options.screenshots?.[fileId] ?? '',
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
