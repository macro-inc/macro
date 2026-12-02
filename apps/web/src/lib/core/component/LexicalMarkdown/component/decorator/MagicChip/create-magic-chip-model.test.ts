import type { MagicChipDecoratorProps } from '@macro-inc/lexical-core';
import {
  handleAgentSessionUpdated,
  invalidateAgentSessionMetadata,
} from '@queries/agent-session/session-metadata-sync';
import { queryClient } from '@queries/client';
import type {
  FoldedMessage,
  FoldedStreamEvent,
  PendingElicitation,
  PendingInteraction,
  SessionMetadata,
} from '@service-agent-fold/generated/types';
import { QueryClientProvider } from '@tanstack/solid-query';
import { createComponent, createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';

/**
 * The shared session, faked: what the machine holds when a chip reads it,
 * and the listeners it would tell about fold events.
 */
const live = vi.hoisted(() => ({
  acquire: vi.fn(),
  load: vi.fn(),
  release: vi.fn(),
  issue: vi.fn(),
  snapshot: {
    messages: [] as unknown[],
    metadata: {} as unknown,
  },
  listeners: new Set<(events: unknown[]) => void>(),
}));
const serviceClient = vi.hoisted(() => ({ get: vi.fn() }));

vi.mock('@queries/agent-session/list-sync', () => ({
  refreshAgentSessionLists: vi.fn(async () => {}),
}));

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return {
    queryClient: new QueryClient({
      defaultOptions: { queries: { retry: false } },
    }),
  };
});
vi.mock('@core/agent-session/AgentSession', () => ({
  AgentSession: {
    acquire: (id: string) => {
      live.acquire(id);
      return {
        id,
        load: live.load,
        snapshot: () => Promise.resolve(live.snapshot),
        subscribe: (listener: (events: unknown[]) => void) => {
          live.listeners.add(listener);
          return () => live.listeners.delete(listener);
        },
        release: live.release,
        issue: live.issue,
      };
    },
  },
}));
vi.mock('@service-agent-harness/client', () => ({
  agentHarnessServiceClient: serviceClient,
}));
vi.mock('@core/user', () => ({
  tryMacroId: (id: string) => (id.startsWith('macro|') ? id : undefined),
  getDisplayName: (id: string) =>
    id === 'macro|alice@macro.com' ? 'Alice Owner' : '',
}));
let viewer = 'macro|alice@macro.com';
vi.mock('@core/context/user', () => ({ useUserId: () => () => viewer }));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: vi.fn(), success: vi.fn() },
}));

import { createMagicChipModel } from './create-magic-chip-model';

/** Fold events, as the session would deliver them. */
const emit = (events: FoldedStreamEvent[]) => {
  for (const listener of live.listeners) listener(events);
};
const onChange = (messages: FoldedMessage[]) =>
  emit(messages.map((message) => ({ kind: 'new' as const, message })));
const onReplace = (messages: FoldedMessage[]) =>
  emit([{ kind: 'replace', messages }]);
const onMetadata = (metadata: SessionMetadata) =>
  emit([{ kind: 'metadata', metadata }]);

function createModel(props: MagicChipDecoratorProps) {
  let model!: ReturnType<typeof createMagicChipModel>;
  createComponent(QueryClientProvider, {
    client: queryClient,
    get children() {
      model = createMagicChipModel(props);
      return null;
    },
  });
  return model;
}

const prompt: FoldedMessage = {
  requestId: null,
  agentSessionId: 'session',
  key: '0:user',
  turn: 0,
  author: { kind: 'user', userId: 'macro|wolf@macro.com' },
  parts: [{ kind: 'text', text: 'Say hi' }],
  stop: null,
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
};

const response: FoldedMessage = {
  requestId: null,
  agentSessionId: 'session',
  key: '0:agent',
  turn: 0,
  author: { kind: 'agent' },
  parts: [{ kind: 'text', text: 'Hi!' }],
  stop: { kind: 'end_turn' },
  pending: false,
  segments: [],
  phase: null,
  postedAt: null,
};

const openResponse: FoldedMessage = {
  ...response,
  parts: [{ kind: 'text', text: 'Setting that up.' }],
  stop: null,
};

const question: PendingElicitation = {
  requestId: 9,
  turn: 0,
  toolCall: 'toolu_evt',
  message: 'Create calendar event?',
  request: {
    kind: 'user_tool',
    tool: 'CreateCalendarEvent',
    draft: { title: 'Q3 sync' },
    schema: { title: null, description: null, properties: [], required: [] },
  },
};

const metadata = (
  pendingElicitation: PendingElicitation | null
): SessionMetadata =>
  ({
    pendingInteractions: pendingElicitation
      ? [{ kind: 'elicitation', ...pendingElicitation }]
      : [],
  }) as unknown as SessionMetadata;

const props = {
  agentSessionId: 'session',
  promptedMessage: { turn: 0, author: 'user' },
  status: 'acp_ready',
} as MagicChipDecoratorProps;

/** Let the fold acquisition and the status fetch settle. */
const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 10));
};

describe('createMagicChipModel', () => {
  beforeEach(() => {
    queryClient.clear();
    vi.clearAllMocks();
    live.listeners.clear();
    live.snapshot = { messages: [prompt, response], metadata: metadata(null) };
    serviceClient.get.mockResolvedValue({
      isOk: () => true,
      isErr: () => false,
      value: {
        status: { kind: 'disconnected' },
        ownerId: 'macro|alice@macro.com',
        canEdit: true,
      },
    });
    live.issue.mockResolvedValue({ isErr: () => false });
    live.load.mockResolvedValue({ session: {}, bot: {} });
  });

  it('reports a failed load only while the chip is mounted', async () => {
    const consoleError = vi
      .spyOn(console, 'error')
      .mockImplementation(() => {});
    const loads: Array<(error: Error) => void> = [];
    live.load.mockImplementation(
      () => new Promise((_, reject) => loads.push(reject))
    );
    const [mounted, unmounted] = [0, 1].map(() =>
      createRoot((dispose) => {
        createModel(props);
        return dispose;
      })
    );
    unmounted?.();
    loads[1]?.(new Error('agent session released: session'));
    await settle();
    expect(consoleError).not.toHaveBeenCalled();

    loads[0]?.(new Error('agent session log could not be fetched: session'));
    await settle();
    expect(consoleError).toHaveBeenCalledOnce();
    mounted?.();
    consoleError.mockRestore();
  });

  it.each([0, '0'])(
    'offers a permission from metadata before its tool arrives, preserving request id %s',
    async (requestId) => {
      const permission: PendingInteraction = {
        kind: 'permission',
        requestId,
        turn: 4,
        toolCall: 'command',
        options: [{ id: 'allow', name: 'Proceed', kind: 'allow_once' }],
      };
      live.snapshot = {
        messages: [],
        metadata: { ...metadata(null), pendingInteractions: [permission] },
      };
      let model!: ReturnType<typeof createMagicChipModel>;
      const dispose = createRoot((dispose) => {
        model = createModel({ ...props, promptedMessage: null });
        return dispose;
      });
      await settle();
      expect(model.presentation()).toMatchObject({
        kind: 'asking',
        asking: { request: permission, canAnswer: true, answering: false },
      });
      onChange([
        {
          ...openResponse,
          turn: 4,
          key: '4:agent',
          parts: [
            {
              kind: 'tool_use',
              id: 'command',
              name: { kind: 'native', name: 'Terminal' },
              status: 'pending',
              detail: {
                kind: 'terminal',
                command: 'echo hi',
                output: null,
                exitCode: null,
              },
            },
          ],
        },
      ]);
      expect(model.presentation()).toMatchObject({
        asking: { action: 'Run command', detail: 'echo hi' },
      });
      expect(
        await model.interactions.respond({
          ...permission,
          answer: { kind: 'selected', optionId: 'allow' },
        })
      ).toBe(true);
      expect(live.issue).toHaveBeenCalledWith({
        type: 'respondToPermission',
        requestId,
        answer: { kind: 'selected', optionId: 'allow' },
      });
      onMetadata(metadata(null));
      expect(model.presentation().kind).not.toBe('asking');
      expect(
        await model.interactions.respond({
          ...permission,
          answer: { kind: 'selected', optionId: 'allow' },
        })
      ).toBe(false);
      dispose();
    }
  );

  it('does not answer a permission from another turn or a read-only session', async () => {
    const permission: PendingInteraction = {
      kind: 'permission',
      requestId: 'approval',
      turn: 1,
      toolCall: 'command',
      options: [],
    };
    live.snapshot = {
      messages: [prompt, openResponse],
      metadata: { ...metadata(null), pendingInteractions: [permission] },
    };
    let model!: ReturnType<typeof createMagicChipModel>;
    const dispose = createRoot((dispose) => {
      model = createModel(props);
      return dispose;
    });
    await settle();
    expect(model.presentation().kind).not.toBe('asking');
    expect(
      await model.interactions.respond({
        ...permission,
        answer: { kind: 'cancelled' },
      })
    ).toBe(false);
    serviceClient.get.mockResolvedValue({
      isOk: () => true,
      isErr: () => false,
      value: { canEdit: false },
    });
    await invalidateAgentSessionMetadata();
    await settle();
    onMetadata({
      ...metadata(null),
      pendingInteractions: [{ ...permission, turn: 0 }],
    });
    expect(model.presentation()).toMatchObject({
      kind: 'asking',
      asking: { canAnswer: false },
    });
    expect(
      await model.interactions.respond({
        ...permission,
        turn: 0,
        answer: { kind: 'cancelled' },
      })
    ).toBe(false);
    expect(live.issue).not.toHaveBeenCalled();
    dispose();
  });

  it.each(['cursor', 'codex-cloud'])(
    'reloads the completed %s session PR on gateway updates and reconnect without folding it',
    async (harness) => {
      const snapshot = (pullRequestUrl: string | null) => ({
        isOk: () => true,
        isErr: () => false,
        value: {
          status: { kind: 'disconnected' },
          harness,
          model: '',
          canEdit: true,
          pullRequestUrl,
        },
      });
      const first = 'https://github.com/org/repo/pull/1';
      const second = 'https://github.com/org/repo/pull/2';
      serviceClient.get.mockResolvedValue(snapshot(null));
      let model!: ReturnType<typeof createMagicChipModel>;
      let sibling!: ReturnType<typeof createMagicChipModel>;
      const dispose = createRoot((dispose) => {
        model = createModel(props);
        sibling = createModel(props);
        return dispose;
      });
      await settle();
      expect(model.header()?.pullRequestUrl).toBeUndefined();
      expect(serviceClient.get).toHaveBeenCalledTimes(1);

      let resolveStale!: (value: ReturnType<typeof snapshot>) => void;
      serviceClient.get.mockReturnValueOnce(
        new Promise((resolve) => {
          resolveStale = resolve;
        })
      );
      const staleUpdate = handleAgentSessionUpdated({
        agentSessionId: 'session',
      });
      await settle();
      serviceClient.get.mockResolvedValue(snapshot(first));
      await handleAgentSessionUpdated({ agentSessionId: 'session' });
      await settle();
      expect(model.header()?.pullRequestUrl).toBe(first);
      expect(model.header()?.agent).toBe(
        harness === 'codex-cloud' ? 'Codex Agent' : 'Grok Build Agent'
      );
      await handleAgentSessionUpdated({ agentSessionId: 'session' });
      await settle();
      expect(model.header()?.pullRequestUrl).toBe(first);
      expect(sibling.header()?.pullRequestUrl).toBe(first);
      resolveStale(snapshot(null));
      await staleUpdate;
      await settle();
      expect(model.header()?.pullRequestUrl).toBe(first);

      onReplace([]);
      expect(model.header()?.pullRequestUrl).toBe(first);
      serviceClient.get.mockResolvedValue(snapshot(second));
      await invalidateAgentSessionMetadata();
      await settle();
      expect(model.header()?.pullRequestUrl).toBe(second);
      expect(sibling.header()?.pullRequestUrl).toBe(second);
      dispose();
      const calls = serviceClient.get.mock.calls.length;
      await handleAgentSessionUpdated({ agentSessionId: 'session' });
      await invalidateAgentSessionMetadata();
      expect(serviceClient.get).toHaveBeenCalledTimes(calls);
    }
  );

  it.each([
    ['in-memory', 'GPT-6.2 Sol'],
    ['macrod', 'GPT-5.6'],
  ])(
    'names the model of a %s session last run on GPT-5.6 %s',
    async (harness, shown) => {
      serviceClient.get.mockResolvedValue({
        isOk: () => true,
        isErr: () => false,
        value: {
          status: { kind: 'disconnected' },
          harness,
          model: 'openai/gpt-5.6',
          canEdit: true,
        },
      });
      let model!: ReturnType<typeof createMagicChipModel>;
      const dispose = createRoot((dispose) => {
        model = createModel(props);
        return dispose;
      });
      await settle();
      expect(model.header()?.model).toBe(shown);
      dispose();
    }
  );

  it.each(['in-memory', 'macro-inmem', 'sandbox'])(
    'names the %s session Macro Agent, not Macro Agent Agent',
    async (harness) => {
      serviceClient.get.mockResolvedValue({
        isOk: () => true,
        isErr: () => false,
        value: {
          status: { kind: 'disconnected' },
          harness,
          model: '',
          canEdit: true,
        },
      });
      let model!: ReturnType<typeof createMagicChipModel>;
      const dispose = createRoot((dispose) => {
        model = createModel(props);
        return dispose;
      });
      await settle();
      expect(model.header()?.agent).toBe('Macro Agent');
      dispose();
    }
  );

  it('restarts an initial pending snapshot when registration arrives', async () => {
    const snapshot = (pullRequestUrl: string | null) => ({
      isErr: () => false,
      value: { status: { kind: 'disconnected' }, pullRequestUrl },
    });
    let resolveInitial!: (value: ReturnType<typeof snapshot>) => void;
    serviceClient.get.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveInitial = resolve;
      })
    );
    let model!: ReturnType<typeof createMagicChipModel>;
    const dispose = createRoot((dispose) => {
      model = createModel(props);
      return dispose;
    });
    await settle();
    const url = 'https://github.com/org/repo/pull/3';
    serviceClient.get.mockResolvedValue(snapshot(url));
    await handleAgentSessionUpdated({ agentSessionId: 'session' });
    await settle();
    expect(model.header()?.pullRequestUrl).toBe(url);
    resolveInitial(snapshot(null));
    await settle();
    expect(model.header()?.pullRequestUrl).toBe(url);
    dispose();
  });

  it('follows the latest turn and streaming updates without rewinding for late patches', async () => {
    let model!: ReturnType<typeof createMagicChipModel>;
    live.snapshot = { messages: [prompt, response], metadata: metadata(null) };
    const dispose = createRoot((dispose) => {
      model = createModel({ ...props, promptedMessage: null });
      return dispose;
    });
    await settle();
    expect(model.presentation()).toEqual({ kind: 'settled', markdown: 'Hi!' });
    onChange([{ ...prompt, turn: 3 }]);
    expect(model.presentation()).not.toMatchObject({ markdown: 'Hi!' });
    onChange([
      {
        ...openResponse,
        turn: 3,
        key: '3:agent',
        parts: [{ kind: 'text', text: 'Newest stream' }],
      },
    ]);
    expect(model.presentation()).toMatchObject({
      kind: 'answering',
      markdown: 'Newest stream',
    });
    onChange([
      {
        ...response,
        turn: 1,
        key: '1:agent',
        parts: [{ kind: 'text', text: 'Late old patch' }],
      },
    ]);
    expect(model.presentation()).toMatchObject({ markdown: 'Newest stream' });
    onChange([
      {
        ...response,
        turn: 3,
        key: '3:agent',
        parts: [{ kind: 'text', text: 'Newest answer' }],
      },
    ]);
    expect(model.presentation()).toEqual({
      kind: 'settled',
      markdown: 'Newest answer',
    });
    onMetadata(metadata({ ...question, turn: 4 }));
    expect(model.presentation()).toMatchObject({
      kind: 'asking',
      asking: {
        request: {
          kind: 'elicitation',
          turn: 4,
        },
      },
    });
    dispose();
    expect(live.release).toHaveBeenCalledOnce();
  });

  it('keeps an explicit message lock when later turns arrive', async () => {
    let model!: ReturnType<typeof createMagicChipModel>;
    const dispose = createRoot((dispose) => {
      model = createModel(props);
      return dispose;
    });
    await settle();
    onChange([
      { ...response, turn: 3, parts: [{ kind: 'text', text: 'New turn' }] },
    ]);
    onMetadata(metadata({ ...question, turn: 3 }));
    expect(model.presentation()).toEqual({ kind: 'settled', markdown: 'Hi!' });
    dispose();
  });

  it('settles after the attached turn completes despite stale acp_ready status', async () => {
    let presentation!: ReturnType<typeof createMagicChipModel>['presentation'];
    const dispose = createRoot((rootDispose) => {
      presentation = createModel(props).presentation;
      return rootDispose;
    });

    await settle();

    expect(presentation()).toEqual({ kind: 'settled', markdown: 'Hi!' });
    expect(live.acquire).toHaveBeenCalledWith('session');

    dispose();
  });

  it('replaces the referenced answer after a successful load', async () => {
    let presentation!: ReturnType<typeof createMagicChipModel>['presentation'];
    const dispose = createRoot((rootDispose) => {
      presentation = createModel(props).presentation;
      return rootDispose;
    });
    await Promise.resolve();
    onReplace([
      prompt,
      { ...response, parts: [{ kind: 'text', text: 'Reconstructed answer' }] },
    ]);
    expect(presentation()).toEqual({
      kind: 'settled',
      markdown: 'Reconstructed answer',
    });
    onReplace([]);
    expect(presentation()).not.toEqual({
      kind: 'settled',
      markdown: 'Reconstructed answer',
    });
    dispose();
  });

  it('hydrates a disconnected status from the session', async () => {
    live.snapshot = { messages: [], metadata: metadata(null) };
    let presentation!: ReturnType<typeof createMagicChipModel>['presentation'];
    const dispose = createRoot((rootDispose) => {
      presentation = createModel(props).presentation;
      return rootDispose;
    });

    await settle();

    expect(presentation()).toEqual({
      kind: 'working',
      activity: { label: 'Session disconnected', busy: false, tone: 'stopped' },
    });

    dispose();
  });

  it('offers a question asked in its turn to an editor, and answers on the request id', async () => {
    live.snapshot = {
      messages: [prompt, openResponse],
      metadata: metadata(question),
    };
    let model!: ReturnType<typeof createMagicChipModel>;
    const dispose = createRoot((rootDispose) => {
      model = createModel(props);
      return rootDispose;
    });

    await settle();

    expect(model.presentation()).toEqual({
      kind: 'asking',
      markdown: 'Setting that up.',
      asking: {
        request: {
          kind: 'elicitation',
          ...question,
        },
        canAnswer: true,
        answering: false,
      },
    });
    expect(
      await model.interactions.respond({
        ...question,
        kind: 'elicitation',
        answer: { action: 'decline' },
      })
    ).toBe(true);
    // The answer rides the session's optimistic path, not a bare POST.
    expect(live.issue).toHaveBeenCalledWith({
      type: 'respondElicitation',
      requestId: 9,
      action: 'decline',
    });

    dispose();
  });

  it('shows another viewer who is being waited on, and sends nothing for them', async () => {
    live.snapshot = {
      messages: [prompt, openResponse],
      metadata: metadata(question),
    };
    serviceClient.get.mockResolvedValue({
      isOk: () => true,
      isErr: () => false,
      value: {
        status: { kind: 'disconnected' },
        ownerId: 'macro|alice@macro.com',
        canEdit: false,
      },
    });
    let model!: ReturnType<typeof createMagicChipModel>;
    const dispose = createRoot((rootDispose) => {
      model = createModel(props);
      return rootDispose;
    });

    await settle();

    const presentation = model.presentation();
    expect(presentation.kind).toBe('asking');
    if (presentation.kind === 'asking') {
      expect(presentation.asking.canAnswer).toBe(false);
    }
    expect(
      await model.interactions.respond({
        ...question,
        kind: 'elicitation',
        answer: { action: 'decline' },
      })
    ).toBe(false);
    expect(live.issue).not.toHaveBeenCalled();

    dispose();
  });

  it('says what a held tool call wants, as yours to the owner', async () => {
    live.snapshot = {
      messages: [prompt, openResponse],
      metadata: {
        pendingInteractions: [
          {
            kind: 'tool_approval',
            approvalId: 'a1',
            turn: 0,
            serverSlug: 'macro',
            serverName: 'Macro',
            toolName: 'GetThread',
            requestedBy: 'macro|bob@macro.com',
          },
        ],
      } as unknown as SessionMetadata,
    };
    serviceClient.get.mockResolvedValue({
      isOk: () => true,
      isErr: () => false,
      value: {
        status: { kind: 'disconnected' },
        ownerId: 'macro|alice@macro.com',
        canEdit: true,
      },
    });
    const action = async () => {
      let presentation!: ReturnType<
        typeof createMagicChipModel
      >['presentation'];
      const dispose = createRoot((rootDispose) => {
        presentation = createModel(props).presentation;
        return rootDispose;
      });
      await settle();
      const shown = presentation();
      dispose();
      return shown.kind === 'asking' ? shown.asking.action : undefined;
    };

    expect(await action()).toBe('Wants to read your email');
    viewer = 'macro|bob@macro.com';
    expect(await action()).toBe("Wants to read the owner's email");
    viewer = 'macro|alice@macro.com';
  });

  it("a question from a later turn is not this chip's, and the live metadata moves it", async () => {
    live.snapshot = {
      messages: [prompt, openResponse],
      metadata: metadata({ ...question, turn: 3 }),
    };
    let presentation!: ReturnType<typeof createMagicChipModel>['presentation'];
    const dispose = createRoot((rootDispose) => {
      presentation = createModel(props).presentation;
      return rootDispose;
    });

    await settle();
    expect(presentation().kind).toBe('answering');

    onMetadata(metadata(question));
    expect(presentation().kind).toBe('asking');

    onMetadata(metadata(null));
    expect(presentation().kind).toBe('answering');

    dispose();
  });
});
