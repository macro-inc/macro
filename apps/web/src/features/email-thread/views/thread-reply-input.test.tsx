import type { ThreadQueryData, ThreadQueryResult } from '@queries/email/thread';
import type { ApiMessage, ApiThread } from '@service-email/generated/schemas';
import { render, waitFor } from '@solidjs/testing-library';
import { createSignal, type JSX, onCleanup } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import type { EmailReplySession } from '../../email-compose/context/email-form-inputs';
import type { LocalDraft } from '../../email-compose/core/local-draft';
import { createComposeContext } from '../../email-compose/tests/capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { EmailThreadStateProvider } from '../context/email-thread-state-context';
import {
  type EmailThreadViewContext,
  EmailThreadViewProvider,
} from '../context/email-thread-view-context';
import {
  createEmailThreadState,
  type EmailThreadState,
} from '../primitives/email-thread-state';
import { createEmailThreadSource } from '../queries/thread-source';
import { createThreadContext, message, thread } from '../tests/fixtures';
import { ThreadReplyInput } from './thread-reply-input';

const newerCopySavedAt = '2026-12-04T04:36:00Z';
const lifecycle = vi.hoisted(() => ({
  mounted: [] as string[],
  disposed: [] as string[],
  sent: undefined as Promise<void> | undefined,
}));
const discovery = vi.hoisted(() => ({
  list: vi.fn<() => Promise<LocalDraft[]>>(async () => []),
  subscribe: vi.fn<(listener: () => void) => () => void>(() => () => {}),
}));
vi.mock('@queries/email/local-drafts', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/email/local-drafts')>()),
  listLocalDrafts: discovery.list,
  localDraftStore: { subscribe: discovery.subscribe },
}));
vi.mock('@queries/client', () => ({
  queryClient: {
    getQueryState: () => undefined,
    getQueryCache: () => ({ subscribe: () => () => {} }),
  },
}));
vi.mock('@queries/calendar/invitations', () => ({
  invalidateInvitationScheduling: vi.fn(),
}));
beforeEach(() => {
  lifecycle.mounted.length = 0;
  lifecycle.disposed.length = 0;
  lifecycle.sent = undefined;
  discovery.list.mockReset().mockResolvedValue([]);
  discovery.subscribe.mockClear();
});
// Probe the wrapper's editor lifetime and focus handoff. This does not verify
// the real rich editor, which still depends on shared application providers.
vi.mock('../../email-compose/views/reply-input', () => ({
  ReplyInputView: (props: {
    replyingTo: () => { db_id: string };
    onEngaged: () => void;
    onNewerCopy?: (copy: { updatedAt: number }) => void;
    session: EmailReplySession;
    preloadedHtml: string;
    sideEffectOnSend?: (id: string) => Promise<void>;
    footer?: JSX.Element;
  }) => {
    const id = props.replyingTo().db_id;
    lifecycle.mounted.push(id);
    onCleanup(() => lifecycle.disposed.push(id));
    return (
      <>
        <button onClick={props.onEngaged}>
          {id}
          <span>{props.preloadedHtml}</span>
        </button>
        <button onClick={() => props.session.exitToThread('last')}>
          Exit reply
        </button>
        <button
          onClick={() =>
            props.onNewerCopy?.({ updatedAt: Date.parse(newerCopySavedAt) })
          }
        >
          Newer copy elsewhere
        </button>
        <button
          onClick={() => {
            lifecycle.sent = props.sideEffectOnSend?.('sent');
          }}
        >
          Complete send
        </button>
        {props.footer}
      </>
    );
  },
}));

it('waits for local reply discovery before mounting an editor and preserves it during refresh', async () => {
  const pending = Promise.withResolvers<LocalDraft[]>();
  discovery.list.mockReturnValueOnce(pending.promise);
  const parent = message('parent');
  let source!: ReturnType<typeof createEmailThreadSource>;
  const view = render(() => {
    source = createEmailThreadSource(() => 'thread', {
      isSuccess: true,
      isLoading: false,
      isError: false,
      resolvedThreadId: 'thread',
      data: { thread: thread([parent]), hasMore: false },
    } as ThreadQueryResult<ThreadQueryData>);
    const context = createThreadContext(source);
    const state = createEmailThreadState(context);
    return (
      <EmailThreadViewProvider
        value={{
          thread: context,
          compose: createComposeContext(),
          rendering: {},
        }}
      >
        <EmailThreadStateProvider value={state}>
          <ThreadReplyInput
            replyingTo={() => parent}
            draft={state.drafts.getDraftForMessage(parent.db_id)}
          />
        </EmailThreadStateProvider>
      </EmailThreadViewProvider>
    );
  });
  try {
    expect(source.isLoading()).toBe(true);
    expect(lifecycle.mounted).toEqual([]);
    await waitFor(() => expect(discovery.list).toHaveBeenCalledOnce());
    pending.resolve([
      {
        key: 'local-reply',
        accountId: 'owner',
        generation: 'generation',
        revision: 1,
        acknowledgedRevision: 0,
        draftId: 'local-reply',
        threadId: 'thread',
        content: {
          subject: 'Reply',
          replying_to_id: 'parent',
          body_html: btoa('<p>Recovered reply</p>'),
        },
        attachments: [],
        status: 'dirty',
        updatedAt: Date.now(),
      },
    ]);
    await waitFor(() =>
      expect(view.getByText('<p>Recovered reply</p>')).toBeDefined()
    );
    expect(source.isLoading()).toBe(false);
    expect(lifecycle.mounted).toEqual(['parent']);
    view.getByText('parent').click();
    const refresh = Promise.withResolvers<LocalDraft[]>();
    discovery.list.mockReturnValueOnce(refresh.promise);
    discovery.subscribe.mock.calls[0][0]();
    expect(source.isLoading()).toBe(false);
    expect(view.getByText('<p>Recovered reply</p>')).toBeDefined();
    refresh.resolve([]);
    await waitFor(() => expect(discovery.list).toHaveBeenCalledTimes(2));
    expect(lifecycle.mounted).toEqual(['parent']);
    expect(lifecycle.disposed).toEqual([]);
  } finally {
    pending.resolve([]);
    view.unmount();
  }
});

function ThreadTestProvider(props: {
  messages: EmailMessage[];
  refresh?: () => Promise<void>;
  present?: () => boolean;
  rendering?: EmailThreadViewContext['rendering'];
  children: (state: EmailThreadState) => JSX.Element;
}) {
  const context = {
    ...createThreadContext({
      thread: () => thread(props.messages),
      ...(props.refresh && { refresh: props.refresh }),
    }),
    present: props.present,
  };
  const state = createEmailThreadState(context);
  return (
    <EmailThreadViewProvider
      value={{
        thread: context,
        compose: createComposeContext(),
        rendering: props.rendering ?? {},
      }}
    >
      <EmailThreadStateProvider value={state}>
        {props.children(state)}
      </EmailThreadStateProvider>
    </EmailThreadViewProvider>
  );
}

it('preserves an engaged composer through a same-message update but resets it for a different reply target', () => {
  const first = message('first');
  const second = message('second');
  const [target, setTarget] = createSignal(first);
  const view = render(() => (
    <ThreadTestProvider messages={[first, second]}>
      {() => <ThreadReplyInput replyingTo={target} />}
    </ThreadTestProvider>
  ));
  try {
    view.getByText('first').click();
    setTarget({ ...first, updated_at: '2026-09-05T00:00:00Z' });
    expect(lifecycle.mounted).toEqual(['first']);
    setTarget(second);
    expect(lifecycle.mounted).toEqual(['first', 'second']);
    expect(lifecycle.disposed).toEqual(['first']);
  } finally {
    view.unmount();
  }
});

it('focuses the sent card in its own pane before the thread refresh finishes', async () => {
  vi.stubGlobal('CSS', { escape: (value: string) => value });
  const refresh = Promise.withResolvers<void>();
  const parent = message('parent');
  const Pane = () => (
    <ThreadTestProvider
      messages={[parent, message('sent')]}
      refresh={() => refresh.promise}
    >
      {(state) => (
        <div ref={state.registerMessagesContainer}>
          <div tabIndex={0} data-testid="sent-card">
            <div data-message-body-id="sent" />
          </div>
          <ThreadReplyInput replyingTo={() => parent} />
        </div>
      )}
    </ThreadTestProvider>
  );
  const view = render(() => (
    <>
      <Pane />
      <Pane />
    </>
  ));
  try {
    view.getAllByText('Complete send')[1].click();
    expect(document.activeElement).toBe(view.getAllByTestId('sent-card')[1]);
    refresh.resolve();
    await refresh.promise;
    expect(document.activeElement).toBe(view.getAllByTestId('sent-card')[1]);
    await lifecycle.sent;
  } finally {
    refresh.resolve();
    view.unmount();
    vi.unstubAllGlobals();
  }
});

it('returns focus to the owning thread when split panes contain the same message', () => {
  vi.stubGlobal('CSS', { escape: (value: string) => value });
  const parent = message('shared-message');
  const Pane = () => (
    <ThreadTestProvider messages={[parent]}>
      {(state) => (
        <div ref={state.registerMessagesContainer}>
          <div tabIndex={0} data-testid="card">
            <div data-message-body-id={parent.db_id} />
          </div>
          <ThreadReplyInput replyingTo={() => parent} />
        </div>
      )}
    </ThreadTestProvider>
  );
  const view = render(() => (
    <>
      <Pane />
      <Pane />
    </>
  ));
  try {
    view.getAllByText('Exit reply')[1].click();
    expect(document.activeElement).toBe(view.getAllByTestId('card')[1]);
    view.getAllByText('Exit reply')[0].click();
    expect(document.activeElement).toBe(view.getAllByTestId('card')[0]);
  } finally {
    view.unmount();
    vi.unstubAllGlobals();
  }
});

const replyParent = message('parent');
const original = message('draft', {
  is_draft: true,
  replying_to_id: 'parent',
  internal_date_ts: undefined,
  body_html_sanitized: btoa('<p>Original reply</p>'),
  updated_at: '2026-12-04T04:34:00Z',
});
// What the agent's EmailDraft.update writes: a text body only.
const rewritten = {
  ...original,
  body_text: 'Rewritten reply',
  body_html_sanitized: null,
  body_macro: null,
  updated_at: '2026-12-04T04:35:32Z',
};

function DraftedThread(props: {
  present?: () => boolean;
  rendering?: EmailThreadViewContext['rendering'];
  refresh: () => Promise<void>;
  messages: () => EmailMessage[];
}) {
  return (
    <ThreadTestProvider
      messages={props.messages()}
      refresh={props.refresh}
      present={props.present}
      rendering={props.rendering}
    >
      {(state) => (
        <ThreadReplyInput
          replyingTo={() => replyParent}
          draft={state.drafts.getDraftForMessage(replyParent.db_id)}
        />
      )}
    </ThreadTestProvider>
  );
}

it.each([
  ['unedited', false, ['parent', 'parent'], 'Rewritten reply'],
  ['edited', true, ['parent'], 'Original reply'],
])(
  'reads the draft again when the person comes back to an %s reply',
  async (_name, edited, mounted, shown) => {
    const [messages, setMessages] = createSignal([replyParent, original]);
    const [present, setPresent] = createSignal(true);
    const refresh = vi.fn(async () => {
      setMessages([replyParent, rewritten]);
    });
    const view = render(() => (
      <DraftedThread messages={messages} present={present} refresh={refresh} />
    ));
    try {
      if (edited) view.getByText('parent').click();
      setPresent(false);
      setPresent(true);
      expect(refresh).toHaveBeenCalledTimes(edited ? 0 : 1);
      await waitFor(() => expect(view.getByText(new RegExp(shown))));
      expect(lifecycle.mounted).toEqual(mounted);
    } finally {
      view.unmount();
    }
  }
);

const editedElsewhere = {
  ...original,
  body_html_sanitized: btoa('<p>Edited in another tab</p>'),
  updated_at: newerCopySavedAt,
};

it.each([
  ['before', ['report', 'show']],
  ['after', ['show', 'report']],
] as const)(
  'remounts a reply typed in here on a newer copy another tab saved, %s the thread shows it',
  (_order, [first, second]) => {
    const [messages, setMessages] = createSignal([replyParent, original]);
    const view = render(() => (
      <DraftedThread messages={messages} refresh={async () => {}} />
    ));
    const steps = {
      report: () => view.getByText('Newer copy elsewhere').click(),
      show: () => setMessages([replyParent, editedElsewhere]),
    };
    try {
      view.getByText('parent').click();
      steps[first]();
      // The form seeds from the thread's draft: it waits for the newer copy.
      expect(lifecycle.mounted).toEqual(['parent']);
      steps[second]();
      expect(lifecycle.mounted).toEqual(['parent', 'parent']);
    } finally {
      view.unmount();
    }
  }
);

it('keeps a reply used again before the thread shows the newer copy', () => {
  const [messages, setMessages] = createSignal([replyParent, original]);
  const view = render(() => (
    <DraftedThread messages={messages} refresh={async () => {}} />
  ));
  try {
    view.getByText('parent').click();
    view.getByText('Newer copy elsewhere').click();
    view.getByText('parent').click();
    setMessages([replyParent, editedElsewhere]);
    expect(lifecycle.mounted).toEqual(['parent']);
  } finally {
    view.unmount();
  }
});

function apiMessage(id: string, overrides: Partial<ApiMessage>): ApiMessage {
  return {
    db_id: id,
    thread_db_id: 'thread',
    link_id: 'inbox',
    created_at: '2026-12-04T04:00:00Z',
    updated_at: '2026-12-04T04:00:00Z',
    to: [],
    cc: [],
    bcc: [],
    draft_generation: 0,
    attachments: [],
    attachments_draft: [],
    attachments_forwarded: [],
    labels: [],
    is_read: true,
    is_draft: false,
    is_sent: false,
    is_starred: false,
    has_attachments: false,
    ...overrides,
  };
}

function apiThread(draft: Partial<ApiMessage>): ApiThread {
  return {
    db_id: 'thread',
    link_id: 'inbox',
    access_level: 'owner',
    inbox_visible: true,
    has_received_mail: true,
    is_read: true,
    created_at: '2026-12-04T04:00:00Z',
    updated_at: '2026-12-04T04:00:00Z',
    messages: [
      apiMessage('parent', { internal_date_ts: '2026-12-04T04:00:00Z' }),
      apiMessage('draft', {
        is_draft: true,
        replying_to_id: 'parent',
        ...draft,
      }),
    ],
  };
}

it.each(['dirty', 'queued', 'unconfirmed'] as const)(
  'keeps a working copy whose save is %s over a newer server draft',
  async (status) => {
    discovery.list.mockResolvedValue([
      {
        key: 'draft',
        accountId: 'owner',
        generation: 'generation',
        revision: 2,
        acknowledgedRevision: 1,
        draftId: 'draft',
        serverDraftId: 'draft',
        threadId: 'thread',
        serverThreadId: 'thread',
        content: {
          subject: 'Re: Review',
          replying_to_id: 'parent',
          body_html: btoa('<p>Edited offline</p>'),
        },
        attachments: [],
        status,
        updatedAt: Date.parse('2026-12-04T04:34:30Z'),
      },
    ]);
    const [data, setData] = createSignal({
      thread: apiThread({
        body_html_sanitized: original.body_html_sanitized,
        updated_at: original.updated_at,
      }),
      hasMore: false,
    });
    const [present, setPresent] = createSignal(true);
    const refetch = vi.fn(async () => {
      setData({
        thread: apiThread({
          body_text: rewritten.body_text,
          updated_at: rewritten.updated_at,
        }),
        hasMore: false,
      });
    });
    const view = render(() => {
      const query: ThreadQueryResult<ThreadQueryData> = {
        resolvedThreadId: 'thread',
        isResolvingIdentity: false,
        get data() {
          return data();
        },
        error: null,
        isLoading: false,
        isFetching: false,
        isFetchingNextPage: false,
        isError: false,
        isSuccess: true,
        isEnabled: true,
        hasNextPage: false,
        fetchNextPage: async () => {},
        refetch,
      };
      const source = createEmailThreadSource(() => 'thread', query);
      const context = { ...createThreadContext(source), present };
      const state = createEmailThreadState(context);
      return (
        <EmailThreadViewProvider
          value={{
            thread: context,
            compose: createComposeContext(),
            rendering: {},
          }}
        >
          <EmailThreadStateProvider value={state}>
            <ThreadReplyInput
              replyingTo={() => replyParent}
              draft={state.drafts.getDraftForMessage(replyParent.db_id)}
            />
          </EmailThreadStateProvider>
        </EmailThreadViewProvider>
      );
    });
    try {
      await waitFor(() =>
        expect(view.getByText('<p>Edited offline</p>')).toBeDefined()
      );
      setPresent(false);
      setPresent(true);
      await waitFor(() => expect(refetch).toHaveBeenCalledOnce());
      await Promise.resolve();
      expect(view.getByText('<p>Edited offline</p>')).toBeDefined();
      expect(lifecycle.mounted).toEqual(['parent']);
      expect(lifecycle.disposed).toEqual([]);
    } finally {
      view.unmount();
    }
  }
);
