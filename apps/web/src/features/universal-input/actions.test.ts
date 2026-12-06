import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { PropertyApiValues } from '@property/types';
import { composeDraftInput } from '@queries/email/graphql/compose';
import type { PropertyDefinition } from '@service-properties/generated/schemas/propertyDefinition';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
} from 'lexical';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { decodeBase64Utf8 } from '../email-compose/core/decode-base64';
import { createInputActions } from './actions';
import { fieldsSchema, type Submission } from './core/input';

const mocks = vi.hoisted(() => ({
  attachments: [] as object[],
  replace: vi.fn(),
  session: vi.fn(),
  history: vi.fn(),
  note: vi.fn(),
  task: vi.fn(),
  taskSnapshot: vi.fn(),
  taskValues: {} as Record<string, PropertyApiValues>,
  taskDefinitions: new Map<string, PropertyDefinition>(),
  definitionsWait: vi.fn<() => Promise<void>>(),
  taskIdWait: vi.fn<() => Promise<void>>(),
  generatedTaskIds: 0,
  accountCurrent: true,
  referencesUnavailable: false,
  saveEmail: vi.fn(),
  deleteEmail: vi.fn(),
  sendEmail: vi.fn(),
  connectGoogle: vi.fn(),
  event: vi.fn(),
  dm: vi.fn(),
  group: vi.fn(),
  message: vi.fn(),
  timeZone: 'UTC',
}));
vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => undefined,
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({
    openWithSplit: (content: unknown) => {
      mocks.replace({ next: content });
      return { status: 'opened' };
    },
  }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false }),
}));
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/featureFlags')>()),
}));
vi.mock('@property/tags', () => ({ useLocalDocTags: vi.fn() }));
vi.mock('@queries/properties/definitions', () => ({}));
vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => ({ isSuccess: false }),
}));
vi.mock('@queries/properties/entity', () => ({
  fetchEntityProperties: vi.fn(),
}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: vi.fn() }),
}));
vi.mock('@app/features/block-md/util/documentComposerProperties', () => ({
  createDocumentComposerTags: () => ({
    composerTags: {},
    createDefinitions: () => new Map(),
  }),
}));
vi.mock('@core/auth', () => ({ useHasPaidAccess: () => () => false }));
vi.mock('@core/email-link', () => ({
  useAddInboxFlow: () => mocks.connectGoogle,
}));
vi.mock('@core/component/Toast/Toast', () => ({ toast: { failure: vi.fn() } }));
vi.mock('@app/features/block-agent/context/pending-session', () => ({
  startPendingSession: mocks.session,
}));
vi.mock('@app/features/agents-view/queries/agent-roster-source', () => ({
  createAgentRosterSource: () => ({
    roster: () => [{ id: 'macro', kind: 'agent', name: 'Macro' }],
  }),
}));
vi.mock('@app/features/agents-view/queries/composer-models', () => ({
  createComposerModels: () => ({
    models: () => [],
    currentModel: () => undefined,
    pending: () => false,
  }),
}));
vi.mock('@core/component/AI/context', () => ({
  useChatInputContext: () => ({
    attachments: {
      attached: () => mocks.attachments,
      setAttached: (value: object[]) => {
        mocks.attachments = value;
      },
    },
  }),
}));
vi.mock('@app/features/agents-view/queries/composer-prompt', () => ({
  buildAgentPrompt: async ({ content }: { content: string }) => content,
}));
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({
    useList: () => ({
      items: () => [
        {
          id: 'team-channel',
          bucket: 'channel',
          data: { name: 'engineering' },
        },
        {
          id: 'julia-dm',
          bucket: 'dm',
          data: { name: 'Julia direct message' },
        },
      ],
    }),
  }),
}));
vi.mock('@core/context/channels', async () => {
  const { directoryChannel, directoryParticipant } = await import(
    '@queries/channel/tests/directory-channel'
  );
  const channel = directoryChannel('team-channel', {
    name: 'engineering',
    participants: ['a', 'b', 'c'].map((id) => directoryParticipant(id)),
  });
  return { useChannelDirectory: () => ({ channels: () => [channel] }) };
});
vi.mock('@queries/contacts/use-references', () => ({
  useContactReferences: () => ({
    lookup: (label: string) =>
      mocks.referencesUnavailable
        ? undefined
        : [
              'john',
              'john adams',
              'john@example.com',
              'macro|john@example.com',
            ].includes(label)
          ? [
              {
                userId: 'macro|john@example.com',
                name: 'John Adams',
                email: 'john@example.com',
              },
            ]
          : [],
    loading: () => mocks.referencesUnavailable,
    error: () => null,
    retry: async () => {},
  }),
}));
vi.mock('@app/features/block-md/queries/create-document-with-tags', () => ({
  createDocumentWithTags: mocks.note,
}));
vi.mock('@app/features/block-md/util/taskComposerProperties', () => ({
  createTaskWithProperties: mocks.task,
  taskCreatePayload: (title: string, content: string, properties: unknown) =>
    JSON.stringify([title, content, properties]),
  defaultTaskPropertyValues: () => ({}),
}));
vi.mock('./queries/task-field-source', () => ({
  createTaskFieldSource: () => ({
    definitions: async () => [],
    createDefinitions: async () => {
      await mocks.definitionsWait();
      return mocks.taskDefinitions;
    },
    values: () => ({ values: mocks.taskValues, unresolved: [] }),
  }),
}));
vi.mock('@queries/task-create', () => ({
  taskCreateId: (id?: string) => id ?? `task-${++mocks.generatedTaskIds}`,
  taskCreateIdFor: async (submissionId: string, payload: string) => {
    await mocks.taskIdWait();
    return `${submissionId}:${payload}`;
  },
  createTask: mocks.taskSnapshot,
}));
vi.mock('@app/features/email-compose/compose-adapter', () => ({
  createEmailComposeContext: () => ({
    accounts: {
      inboxes: () => [
        { id: 'inbox', email_address: 'me@example.com' },
        { id: 'work', email_address: 'me@work.example.com' },
      ],
      primaryId: () => 'inbox',
      loading: () => false,
    },
    drafts: { saveDraft: mocks.saveEmail, deleteDraft: mocks.deleteEmail },
    delivery: { sendMessage: mocks.sendEmail },
  }),
}));
vi.mock('@queries/auth/account-scope', () => ({
  captureQueryAccount: (userId: string) => ({ userId, session: 0 }),
  assertQueryAccount: () => {
    if (!mocks.accountCurrent) throw new Error('Query account changed');
  },
}));
vi.mock('@queries/calendar/calendars', () => ({
  useVisibleCalendarsQuery: () => ({
    isSuccess: true,
    data: [
      {
        id: 'calendar',
        isWritable: true,
        isPrimary: true,
        emailLinkId: 'inbox',
      },
    ],
  }),
}));
vi.mock('@queries/calendar/mutations', () => ({
  useCreateCalendarEventMutation: () => ({ mutateAsync: mocks.event }),
}));
vi.mock('@queries/channel/get-or-create-dm', () => ({
  useGetOrCreateDirectMessageMutation: () => ({ mutateAsync: mocks.dm }),
  useGetOrCreatePrivateChannelMutation: () => ({ mutateAsync: mocks.group }),
}));
vi.mock('@queries/messages/mutations', () => ({
  useSendMessageMutation: () => ({ mutateAsync: mocks.message }),
}));
vi.mock('@queries/history/history', () => ({
  useUpsertToHistoryMutation: () => ({ mutate: mocks.history }),
}));
vi.mock('@service-cognition/client', () => ({
  cognitionApiServiceClient: {},
}));
vi.mock('@app/features/calendar-view/calendar-navigation', () => ({
  calendarViewContent: (params: object) => ({
    type: 'component',
    id: 'calendar',
    params,
  }),
}));

function input(intent: Submission['intent'], values = {}): Submission {
  return {
    intent,
    id: 'retry-id',
    text: 'Original **Markdown**',
    fields: fieldsSchema.parse({
      title: 'Title',
      body: 'Hello John',
      subject: 'Subject',
      recipients: 'John',
      start: '2026-10-10T15:00',
      end: '2026-10-10T16:00',
      ...values,
    }),
  };
}
const UUID_V7 =
  /^[\da-f]{8}-[\da-f]{4}-7[\da-f]{3}-[89ab][\da-f]{3}-[\da-f]{12}$/;
async function withActions<T>(
  snapshot: Submission,
  run: (actions: ReturnType<typeof createInputActions>) => Promise<T>
) {
  return await createRoot(async (dispose) => {
    try {
      const actions = createInputActions(
        () => snapshot.fields,
        'macro|me@example.com',
        {
          navigate: (next) => mocks.replace({ next }),
          intent: () => snapshot.intent,
          eventTimeZone: () => mocks.timeZone,
        }
      );
      return await run(actions);
    } finally {
      dispose();
    }
  });
}
async function execute(snapshot: Submission) {
  return await withActions(snapshot, (actions) => actions.submit(snapshot));
}
beforeEach(() => {
  vi.clearAllMocks();
  mocks.attachments = [];
  mocks.note.mockResolvedValue({ documentId: 'note' });
  mocks.task.mockResolvedValue({ documentId: 'task' });
  mocks.taskSnapshot.mockResolvedValue(
    ok({ kind: 'committed', task: { id: 'task', properties: [] } })
  );
  mocks.taskValues = {};
  mocks.taskDefinitions = new Map();
  mocks.definitionsWait.mockResolvedValue(undefined);
  mocks.taskIdWait.mockResolvedValue(undefined);
  mocks.generatedTaskIds = 0;
  mocks.accountCurrent = true;
  mocks.referencesUnavailable = false;
  mocks.timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  mocks.session.mockReturnValue('session');
  mocks.saveEmail.mockResolvedValue({
    draftId: 'draft',
    threadId: 'thread',
    inboxId: 'inbox',
  });
  mocks.sendEmail.mockResolvedValue({ threadId: 'thread', inboxId: 'inbox' });
  mocks.event.mockResolvedValue({ id: 'event' });
  mocks.dm.mockResolvedValue({ channel_id: 'dm' });
  mocks.message.mockResolvedValue({ id: 'message' });
});

describe('destination adapters', () => {
  it('requests Gmail and calendar consent for the selected Google account', async () => {
    await createRoot(async (dispose) => {
      try {
        await createInputActions(
          () => input('email').fields,
          'macro|me@example.com',
          {
            navigate: (next) => mocks.replace({ next }),
            intent: () => 'email',
            eventTimeZone: () => mocks.timeZone,
          }
        ).connectGoogle();
        expect(mocks.connectGoogle).toHaveBeenCalledWith({
          scopes: 'gmail_and_calendar',
          emailAddress: 'me@example.com',
        });
      } finally {
        dispose();
      }
    });
  });
  it('starts an agent session for AI', async () => {
    const result = await execute(input('ai'));
    expect(mocks.session).toHaveBeenCalledWith(
      expect.objectContaining({
        prompt: 'Original **Markdown**',
        submitSurface: 'other',
      })
    );
    expect(mocks.replace).not.toHaveBeenCalled();
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledOnce();
  });
  it('opens global search with the extracted query', async () => {
    const result = await execute(
      input('search', { query: 'quarterly budget' })
    );
    expect(mocks.replace).not.toHaveBeenCalled();
    expect(result.takesKeyboard).toBe(true);
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        id: 'search',
        preserveParams: true,
        params: expect.objectContaining({ initialQuery: 'quarterly budget' }),
      }),
    });
  });
  it('resolves an extracted email inbox during validation and submission', async () => {
    const snapshot = input('search', {
      query: 'budget',
      searchFilters: JSON.stringify({
        type: 'email',
        email: { inboxIds: ['me@example.com'], importance: false },
      }),
    });
    const result = await execute(snapshot);
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        params: expect.objectContaining({
          initialQuery: 'type:email inbox:me@example.com in:noise budget',
        }),
      }),
    });
    await expect(
      execute(
        input('search', {
          query: 'budget',
          searchFilters: JSON.stringify({
            type: 'email',
            email: { inboxIds: ['missing@example.com'] },
          }),
        })
      )
    ).rejects.toThrow();
  });
  it('opens global search on a channel by its name', async () => {
    const searchFilters = JSON.stringify({
      type: 'channels',
      channels: { in: ['team-channel'], from: [] },
    });
    const result = await execute(
      input('search', { query: 'budget', searchFilters })
    );
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        id: 'search',
        params: expect.objectContaining({
          initialQuery: 'type:channel in:#engineering budget',
          initialBindings: [
            { token: 'in:#engineering', channelIds: ['team-channel'] },
          ],
        }),
      }),
    });
  });
  it('opens global search on a DM by its name, bound to its id', async () => {
    const searchFilters = JSON.stringify({
      type: 'channels',
      channels: { in: ['julia-dm'], from: ['John'] },
    });
    const result = await execute(
      input('search', { query: 'budget', searchFilters })
    );
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        id: 'search',
        params: expect.objectContaining({
          initialQuery:
            'type:channel in:#"Julia direct message" from:john@example.com budget',
          initialBindings: [
            {
              token: 'in:#"Julia direct message"',
              channelIds: ['julia-dm'],
            },
          ],
        }),
      }),
    });
  });
  it('opens a sender-only message search, which the service lists with no word', async () => {
    const result = await execute(
      input('search', {
        query: '',
        searchFilters: JSON.stringify({
          type: 'channels',
          channels: { in: [], from: ['John'] },
        }),
      })
    );
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledWith({
      next: expect.objectContaining({
        id: 'search',
        params: expect.objectContaining({
          initialQuery: 'type:channel from:john@example.com',
        }),
      }),
    });
  });
  it('saves the visible event description through the existing calendar API', async () => {
    await execute(input('calendar', { body: 'Discuss the launch plan' }));
    expect(mocks.event).toHaveBeenCalledWith(
      expect.objectContaining({ description: '<p>Discuss the launch plan</p>' })
    );
  });
  it('preserves complete Markdown in notes', async () => {
    const result = await execute(
      input('note', { body: 'Original **Markdown**' })
    );
    expect(mocks.note.mock.calls[0].slice(0, 2)).toEqual([
      'Title',
      'Original **Markdown**',
    ]);
    result.open?.();
    expect(mocks.replace).toHaveBeenCalledWith({
      next: { type: 'md', id: 'note' },
    });
  });
  it.each(['# Reviewed note\n\n- Keep **this** detail', ''])(
    'creates a note from the visible body %j instead of the source draft',
    async (body) => {
      await execute(input('note', { body }));
      expect(mocks.note.mock.calls[0].slice(0, 2)).toEqual(['Title', body]);
    }
  );
  it('creates tasks through the shared property-aware mutation', async () => {
    mocks.taskValues = {
      [SYSTEM_PROPERTY_IDS.DUE_DATE]: {
        valueType: 'DATE',
        value: new Date('2026-10-12T12:00:00'),
      },
    };
    await execute(input('task', { due_date: '2026-10-12' }));
    expect(mocks.task.mock.calls[0].slice(0, 2)).toEqual([
      'Title',
      'Hello John',
    ]);
    expect(mocks.task.mock.calls[0][2]).toEqual([
      expect.arrayContaining([expect.objectContaining({ valueType: 'DATE' })]),
    ]);
  });
  it.each([{ ids: ['julia'] }, { ids: ['julia', 'alex'] }])(
    'preserves all selected assignees in the final task creation payload: $ids',
    async ({ ids }) => {
      const refs = ids.map((entity_id) => ({
        entity_id,
        entity_type: 'USER' as const,
      }));
      mocks.taskValues = {
        [SYSTEM_PROPERTY_IDS.ASSIGNEES]: { valueType: 'ENTITY', refs },
      };
      mocks.taskDefinitions.set(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
        id: SYSTEM_PROPERTY_IDS.ASSIGNEES,
        display_name: 'Assignees',
        data_type: 'ENTITY',
        is_multi_select: true,
        specific_entity_type: 'USER',
        is_metadata: false,
        is_system: true,
        owner: { scope: 'system' },
        created_at: '',
        updated_at: '',
      });
      const real = await vi.importActual<
        typeof import('@app/features/block-md/util/taskComposerProperties')
      >('@app/features/block-md/util/taskComposerProperties');
      mocks.task.mockImplementationOnce(real.createTaskWithProperties);
      await execute(input('task'));
      const [task] = mocks.taskSnapshot.mock.calls[0] ?? [];
      expect(task.properties).toEqual([
        expect.objectContaining({
          definitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
          input: {
            multiEntityReference: ids.map((entityId) =>
              expect.objectContaining({ entityId })
            ),
          },
        }),
      ]);
    }
  );
  it('saves then sends email through the shared delivery lifecycle', async () => {
    await execute(input('email'));
    expect(mocks.saveEmail).toHaveBeenCalledWith(
      expect.objectContaining({
        inboxId: 'inbox',
        draft: expect.objectContaining({
          body_text: 'Hello John',
          to: [{ email: 'john@example.com', name: 'John Adams' }],
        }),
      })
    );
    expect(mocks.sendEmail).toHaveBeenCalledWith(
      expect.objectContaining({
        inboxId: 'inbox',
        message: expect.objectContaining({
          db_id: 'draft',
          thread_db_id: 'thread',
        }),
      })
    );
  });
  it('saves a new email under a draft handle the save accepts', async () => {
    await execute(input('email'));
    const { draft, clientHandles, inboxId } = mocks.saveEmail.mock.calls[0][0];
    // A minted id is a client handle; `db_id` holds only server ids.
    expect(clientHandles.draftId).toMatch(UUID_V7);
    expect(draft.db_id).toBeUndefined();
    // The real save maps the handle; it refuses a draft without one.
    expect(composeDraftInput(draft, inboxId, clientHandles).draftId).toBe(
      clientHandles.draftId
    );
  });
  it('sends the draft under the ids its save returned', async () => {
    await execute(input('email'));
    const { message, clientHandles } = mocks.sendEmail.mock.calls[0][0];
    expect(message).toMatchObject({ db_id: 'draft', thread_db_id: 'thread' });
    expect(clientHandles).toBeUndefined();
  });
  it('saves a new draft under a draft handle the save accepts', async () => {
    const submission = input('email');
    await withActions(submission, (actions) =>
      actions.saveEmailDraft(submission)
    );
    const { draft, clientHandles, inboxId } = mocks.saveEmail.mock.calls[0][0];
    expect(clientHandles.draftId).toMatch(UUID_V7);
    expect(draft.db_id).toBeUndefined();
    expect(composeDraftInput(draft, inboxId, clientHandles).draftId).toBe(
      clientHandles.draftId
    );
  });
  it('retries a task under its id, and an edited one under a new id', async () => {
    mocks.task.mockResolvedValueOnce(null).mockResolvedValueOnce(null);
    const submission = input('task');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow();
      await expect(actions.submit(submission)).rejects.toThrow();
      submission.fields.title = 'Edited';
      await actions.submit(submission);
    });
    const ids = mocks.task.mock.calls.map(([, , , , , options]) => options?.id);
    expect(ids[1]).toBe(ids[0]);
    expect(ids[0]).toMatch(/^retry-id:/);
    expect(ids[2]).toMatch(/^retry-id:.*Edited/);
  });
  it('sends a submission from a new instance under its earlier id, and an edited one under a new id', async () => {
    mocks.task.mockResolvedValueOnce(null).mockResolvedValueOnce(null);
    const submission = input('task');
    const sendOnce = () =>
      withActions(submission, async (actions) => {
        await expect(actions.submit(submission)).rejects.toThrow();
      });
    await sendOnce();
    await sendOnce();
    submission.fields.title = 'Edited';
    await withActions(submission, (actions) => actions.submit(submission));
    const ids = mocks.task.mock.calls.map(([, , , , , options]) => options?.id);
    expect(ids[1]).toBe(ids[0]);
    expect(ids[2]).not.toBe(ids[0]);
  });
  it('sends a task again under a new id once the server refuses its id', async () => {
    mocks.task
      .mockImplementationOnce(async (...args) => {
        args[5]?.onIdSpent?.();
        return null;
      })
      .mockResolvedValueOnce({ documentId: 'task' });
    const submission = input('task');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow();
      await actions.submit(submission);
    });
    const ids = mocks.task.mock.calls.map(([, , , , , options]) => options?.id);
    expect(ids[0]).toMatch(/^retry-id:/);
    expect(ids[1]).toBe('task-1');
  });
  it('sends a task under another new id when its replacement is refused too', async () => {
    const spend = async (...args: Parameters<typeof mocks.task>) => {
      args[5]?.onIdSpent?.();
      return null;
    };
    mocks.task
      .mockImplementationOnce(spend)
      .mockImplementationOnce(spend)
      .mockResolvedValueOnce({ documentId: 'task' });
    const submission = input('task');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow();
      await expect(actions.submit(submission)).rejects.toThrow();
      await actions.submit(submission);
    });
    const ids = mocks.task.mock.calls.map(([, , , , , options]) => options?.id);
    expect(ids.slice(1)).toEqual(['task-1', 'task-2']);
  });
  it('retries a failed save under the same draft handle', async () => {
    mocks.saveEmail.mockRejectedValueOnce(new Error('offline'));
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow('offline');
      await actions.submit(submission);
    });
    const [first, second] = mocks.saveEmail.mock.calls.map(
      ([call]) => call.clientHandles?.draftId
    );
    expect(first).toMatch(UUID_V7);
    expect(second).toBe(first);
    expect(mocks.sendEmail).toHaveBeenCalledTimes(1);
  });
  it('retries a failed send by sending the draft it saved', async () => {
    mocks.sendEmail.mockRejectedValueOnce(new Error('refused'));
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow('refused');
      submission.fields.body = 'Hello John, see you at one';
      await actions.submit(submission);
    });
    // Saving a confirmed draft again would queue a working copy the send
    // then refuses; the send carries the whole message instead.
    expect(mocks.saveEmail).toHaveBeenCalledTimes(1);
    const [first, retry] = mocks.sendEmail.mock.calls.map(([call]) => call);
    for (const send of [first, retry])
      expect(send.message).toMatchObject({
        db_id: 'draft',
        thread_db_id: 'thread',
      });
    expect(retry.message.body_macro).toBe('Hello John, see you at one');
  });
  it('saves into the draft a failed send saved', async () => {
    mocks.sendEmail.mockRejectedValueOnce(new Error('refused'));
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow('refused');
      await actions.saveEmailDraft(submission);
    });
    const save = mocks.saveEmail.mock.calls[1][0];
    expect(save.draft).toMatchObject({
      db_id: 'draft',
      thread_db_id: 'thread',
    });
    expect(save.clientHandles).toBeUndefined();
  });
  it('moves a failed send to another inbox by deleting its draft', async () => {
    mocks.sendEmail.mockRejectedValueOnce(new Error('refused'));
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow('refused');
      // A draft stays in its inbox: the retry from another one saves anew.
      submission.fields.inboxId = 'work';
      await actions.submit(submission);
    });
    expect(mocks.deleteEmail).toHaveBeenCalledWith({
      draftId: 'draft',
      threadId: 'thread',
      inboxId: 'inbox',
    });
    const retry = mocks.saveEmail.mock.calls[1][0];
    expect(retry.inboxId).toBe('work');
    expect(retry.draft.db_id).toBeUndefined();
    expect(retry.clientHandles.draftId).toMatch(UUID_V7);
    expect(retry.clientHandles.draftId).not.toBe(
      mocks.saveEmail.mock.calls[0][0].clientHandles.draftId
    );
    expect(mocks.sendEmail.mock.calls[1][0].inboxId).toBe('work');
  });
  it('keeps the draft when deleting it from its inbox fails', async () => {
    mocks.sendEmail.mockRejectedValueOnce(new Error('refused'));
    mocks.deleteEmail.mockRejectedValueOnce(new Error('not deleted'));
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow('refused');
      submission.fields.inboxId = 'work';
      await expect(actions.submit(submission)).rejects.toThrow('not deleted');
      submission.fields.inboxId = 'inbox';
      await actions.submit(submission);
    });
    expect(mocks.saveEmail).toHaveBeenCalledTimes(1);
    expect(mocks.sendEmail).toHaveBeenCalledTimes(2);
    expect(mocks.sendEmail.mock.calls[1][0].message).toMatchObject({
      db_id: 'draft',
      thread_db_id: 'thread',
    });
  });
  it('saves a later submission as a new draft', async () => {
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await actions.submit(submission);
      await actions.submit({ ...submission, id: 'next-id' });
    });
    const [first, second] = mocks.saveEmail.mock.calls.map(
      ([call]) => call.clientHandles?.draftId
    );
    expect(second).toMatch(UUID_V7);
    expect(second).not.toBe(first);
  });
  it('explicitly saves an unfinished email through the shared draft adapter without delivery', async () => {
    await createRoot(async (dispose) => {
      try {
        const submission = input('email', {
          recipients: '',
          subject: '',
          body: 'Still thinking…',
        });
        const actions = createInputActions(
          () => submission.fields,
          'macro|me@example.com',
          {
            navigate: (next) => mocks.replace({ next }),
            intent: () => submission.intent,
            eventTimeZone: () => mocks.timeZone,
          }
        );
        expect(mocks.saveEmail).not.toHaveBeenCalled();
        expect(actions.validateEmailDraft(submission)).toBeUndefined();
        const result = await actions.saveEmailDraft(submission);
        expect(mocks.saveEmail).toHaveBeenCalledWith(
          expect.objectContaining({
            inboxId: 'inbox',
            draft: expect.objectContaining({
              subject: '',
              to: [],
              body_text: 'Still thinking…',
            }),
          })
        );
        expect(mocks.sendEmail).not.toHaveBeenCalled();
        expect(result.message).toBe('Email draft saved');
        result.open?.();
        expect(mocks.replace).toHaveBeenCalledWith({
          next: { type: 'email', id: 'thread' },
        });
      } finally {
        dispose();
      }
    });
  });
  it('sends escaped HTML with Unicode and line breaks matching the visible body', async () => {
    const body = 'Hi José 👋\nBring <notes> & coffee';
    await execute(input('email', { body }));
    const draft = mocks.saveEmail.mock.calls[0][0].draft;
    const html = decodeBase64Utf8(draft.body_html);
    const parsed = new DOMParser().parseFromString(html, 'text/html');
    expect(parsed.body.textContent).toBe('Hi José 👋Bring <notes> & coffee');
    expect(parsed.querySelector('br')).not.toBeNull();
    expect(parsed.querySelector('notes')).toBeNull();
    expect(draft.body_text).toBe(body);
    expect(mocks.sendEmail.mock.calls[0][0].message.body_html).toBe(
      draft.body_html
    );
  });
  it('sends the shared editor’s rich HTML through the existing email preparation pipeline', async () => {
    const editor = createEditor();
    editor.update(
      () => {
        $getRoot().append(
          $createParagraphNode().append(
            $createTextNode('Hello José').toggleFormat('bold')
          )
        );
      },
      { discrete: true }
    );
    await createRoot(async (dispose) => {
      try {
        const submission = input('email', { body: '**Hello José**' });
        const actions = createInputActions(
          () => submission.fields,
          'macro|me@example.com',
          {
            navigate: (next) => mocks.replace({ next }),
            intent: () => submission.intent,
            eventTimeZone: () => mocks.timeZone,
          }
        );
        actions.captureEmailEditor(editor);
        await actions.submit(submission);
        const draft = mocks.saveEmail.mock.calls[0][0].draft;
        const parsed = new DOMParser().parseFromString(
          decodeBase64Utf8(draft.body_html),
          'text/html'
        );
        expect(parsed.querySelector('strong, b')?.textContent).toBe(
          'Hello José'
        );
        expect(draft.body_text).toBe('Hello José');
        expect(draft.body_macro).toBe('**Hello José**');
      } finally {
        dispose();
      }
    });
  });
  it('creates a timed event with retry identity and no inferred invitation', async () => {
    await execute(input('calendar'));
    expect(mocks.event).toHaveBeenCalledWith(
      expect.objectContaining({
        calendarId: 'calendar',
        idempotencyKey: 'retry-id',
        attendees: [],
        time: expect.objectContaining({
          startsAt: new Date('2026-10-10T15:00').toISOString(),
          endsAt: new Date('2026-10-10T16:00').toISOString(),
        }),
      })
    );
  });
  it('creates a weekly event at its clock time in the account’s zone, not the device’s', async () => {
    mocks.timeZone = 'America/New_York';
    await execute(
      input('calendar', {
        start: '2026-12-07T10:00',
        end: '2026-12-07T10:30',
        recurrence: JSON.stringify({
          frequency: 'WEEKLY',
          interval: 1,
          byDay: ['MO'],
          ends: { kind: 'never' },
        }),
      })
    );
    expect(mocks.event).toHaveBeenCalledWith(
      expect.objectContaining({
        time: {
          kind: 'timed',
          startsAt: '2026-12-07T15:00:00.000Z',
          endsAt: '2026-12-07T15:30:00.000Z',
          timeZone: 'America/New_York',
        },
        recurrenceLines: ['RRULE:FREQ=WEEKLY;BYDAY=MO'],
      })
    );
  });
  it('asks for an event title, a start, and an end after the start before creating it', async () => {
    const untitled = input('calendar', { title: ' ' });
    const unscheduled = input('calendar', { start: '' });
    const backwards = input('calendar', { end: '2026-10-10T14:00' });
    const problems = await withActions(untitled, async (actions) =>
      [untitled, unscheduled, backwards].map(actions.validate)
    );
    expect(problems).toEqual([
      'Add a title',
      'Enter a start date.',
      'End time must be after the start time.',
    ]);
  });
  it('acknowledges an event whose committed identity is unavailable without an open action', async () => {
    mocks.event.mockResolvedValueOnce(undefined);
    const result = await execute(input('calendar'));
    expect(result).toEqual({ message: 'Event created', open: undefined });
    expect(mocks.event).toHaveBeenCalledOnce();
  });
  it('resolves a DM only at submission and keeps the message retry ID', async () => {
    await execute(input('message'));
    expect(mocks.dm).toHaveBeenCalledWith({
      recipient_id: 'macro|john@example.com',
    });
    expect(mocks.message).toHaveBeenCalledWith(
      expect.objectContaining({
        parent: { type: 'channel', id: 'dm' },
        optimisticId: 'retry-id',
        message: { content: 'Hello John', mentions: [] },
      })
    );
  });
  it('preserves authored mentions using the channel payload adapter', async () => {
    const snapshot = input('message');
    await createRoot(async (dispose) => {
      try {
        const actions = createInputActions(
          () => snapshot.fields,
          'macro|me@example.com',
          {
            navigate: (next) => mocks.replace({ next }),
            intent: () => snapshot.intent,
            eventTimeZone: () => mocks.timeZone,
          }
        );
        actions.captureMessageMentions(() => [
          { itemType: 'user', itemId: 'macro|john@example.com' },
        ]);
        await actions.submit(snapshot);
      } finally {
        dispose();
      }
    });
    expect(mocks.message).toHaveBeenCalledWith(
      expect.objectContaining({
        message: {
          content: 'Hello John',
          mentions: [
            { entity_type: 'user', entity_id: 'macro|john@example.com' },
          ],
        },
      })
    );
  });
  it('saves selected note tags alongside the visible body', async () => {
    await execute(
      input('note', {
        noteTags: JSON.stringify({
          'tag-definition': {
            valueType: 'SELECT_STRING',
            values: ['tag-option'],
          },
        }),
      })
    );
    expect(mocks.note).toHaveBeenCalledWith(
      'Title',
      'Hello John',
      [
        [
          'tag-definition',
          { valueType: 'SELECT_STRING', values: ['tag-option'] },
        ],
      ],
      expect.any(Map),
      expect.any(Function)
    );
  });
  it('keeps the submitted task identities when inference changes while definitions load', async () => {
    const started = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    mocks.definitionsWait.mockImplementation(async () => {
      started.resolve();
      await release.promise;
    });
    mocks.taskValues = {
      [SYSTEM_PROPERTY_IDS.ASSIGNEES]: {
        valueType: 'ENTITY',
        refs: [{ entity_id: 'macro|chosen@example.com', entity_type: 'USER' }],
      },
    };
    const submitting = execute(input('task'));
    await started.promise;
    mocks.taskValues = {};
    release.resolve();
    await submitting;
    expect(mocks.task.mock.calls[0][2]).toContainEqual([
      SYSTEM_PROPERTY_IDS.ASSIGNEES,
      {
        valueType: 'ENTITY',
        refs: [{ entity_id: 'macro|chosen@example.com', entity_type: 'USER' }],
      },
    ]);
  });
  it('does not create a task after the submitting account changes during definition loading', async () => {
    const started = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    mocks.definitionsWait.mockImplementation(async () => {
      started.resolve();
      await release.promise;
    });
    const submitting = execute(input('task'));
    await started.promise;
    mocks.accountCurrent = false;
    const rejected = expect(submitting).rejects.toThrow(
      'Query account changed'
    );
    release.resolve();
    await rejected;
    expect(mocks.task).not.toHaveBeenCalled();
  });
  it('does not create a task after the submitting account changes while its id is made', async () => {
    const started = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    mocks.taskIdWait.mockImplementation(async () => {
      started.resolve();
      await release.promise;
    });
    const submitting = execute(input('task'));
    await started.promise;
    mocks.accountCurrent = false;
    const rejected = expect(submitting).rejects.toThrow(
      'Query account changed'
    );
    release.resolve();
    await rejected;
    expect(mocks.task).not.toHaveBeenCalled();
  });
  it('does not guess inferred names when reference evidence is incomplete', async () => {
    mocks.referencesUnavailable = true;
    await expect(execute(input('email'))).rejects.toThrow('specific recipient');
    await expect(
      execute(input('message', { recipients: '#engineering' }))
    ).rejects.toThrow('specific recipient');
    expect(mocks.saveEmail).not.toHaveBeenCalled();
    expect(mocks.message).not.toHaveBeenCalled();
    await execute(input('message', { recipients: 'team-channel' }));
    expect(mocks.message).toHaveBeenCalledWith(
      expect.objectContaining({
        parent: { type: 'channel', id: 'team-channel' },
      })
    );
  });
  it('does not send a saved email draft after the account changes', async () => {
    mocks.saveEmail.mockImplementationOnce(async () => {
      mocks.accountCurrent = false;
      return { draftId: 'draft', threadId: 'thread', inboxId: 'inbox' };
    });
    await expect(execute(input('email'))).rejects.toThrow(
      'Query account changed'
    );
    expect(mocks.sendEmail).not.toHaveBeenCalled();
  });
  it('does not save a moved draft after the account changes during its delete', async () => {
    mocks.sendEmail.mockRejectedValueOnce(new Error('refused'));
    mocks.deleteEmail.mockImplementationOnce(async () => {
      mocks.accountCurrent = false;
    });
    const submission = input('email');
    await withActions(submission, async (actions) => {
      await expect(actions.submit(submission)).rejects.toThrow('refused');
      submission.fields.inboxId = 'work';
      await expect(actions.submit(submission)).rejects.toThrow(
        'Query account changed'
      );
    });
    expect(mocks.saveEmail).toHaveBeenCalledTimes(1);
    expect(mocks.sendEmail).toHaveBeenCalledTimes(1);
  });
  it('does not send a message after account replacement during DM creation', async () => {
    mocks.dm.mockImplementationOnce(async () => {
      mocks.accountCurrent = false;
      return { channel_id: 'dm' };
    });
    await expect(execute(input('message'))).rejects.toThrow(
      'Query account changed'
    );
    expect(mocks.message).not.toHaveBeenCalled();
  });
  it('posts to an existing channel without creating a DM', async () => {
    await execute(input('message', { recipients: '#engineering' }));
    expect(mocks.dm).not.toHaveBeenCalled();
    expect(mocks.message).toHaveBeenCalledWith(
      expect.objectContaining({
        parent: { type: 'channel', id: 'team-channel' },
      })
    );
  });
  it('blocks unknown message recipients and unsupported attachments', async () => {
    await expect(
      execute(input('message', { recipients: 'Unknown' }))
    ).rejects.toThrow('specific recipient');
    mocks.attachments = [{}];
    await expect(execute(input('note'))).rejects.toThrow('Attached context');
    expect(mocks.note).not.toHaveBeenCalled();
    expect(mocks.message).not.toHaveBeenCalled();
  });
  it.each(['', '   ', ', ;\n,'])(
    'blocks empty message addressing %j',
    async (recipients) => {
      await expect(execute(input('message', { recipients }))).rejects.toThrow(
        'Choose at least one recipient'
      );
      expect(mocks.dm).not.toHaveBeenCalled();
      expect(mocks.group).not.toHaveBeenCalled();
      expect(mocks.message).not.toHaveBeenCalled();
    }
  );
});
