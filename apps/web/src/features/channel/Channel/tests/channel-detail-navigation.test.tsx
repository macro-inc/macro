import { createBlockOrchestrator } from '@core/orchestrator';
import type { DirectoryChannel } from '@queries/channel/directory-core';
import {
  directoryChannel,
  directoryParticipant,
} from '@queries/channel/tests/directory-channel';
import { cleanup, render } from '@solidjs/testing-library';
import {
  type Accessor,
  createComputed,
  createSignal,
  type JSX,
} from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ChannelTargetRequest } from '../ChannelSurface';
import { useChannelTab } from '../ChannelTabContext';
import { type ChannelTabId, DEFAULT_CHANNEL_TAB } from '../channel-tabs';

const orchestrator = createBlockOrchestrator();
const mocks = vi.hoisted(() => ({
  pass: (props: { children?: JSX.Element }) => props.children,
  requests: [] as (ChannelTargetRequest | undefined)[],
  joinRequested: false,
  native: false,
  channel: undefined as DirectoryChannel | undefined,
  dmWork: [] as { direct: boolean; members: readonly string[] }[],
  restoredMessages: [] as unknown[],
  entryState: undefined as Record<string, unknown> | undefined,
  navigationCause: 'fresh',
  captors: new Map<string, () => unknown>(),
  surfaceSnapshot: undefined as unknown,
  callTabIds: [] as (string | undefined)[],
}));

const analytics = vi.hoisted(() => ({ pageView: vi.fn(), track: vi.fn() }));
// None of these conversations is a DM with an agent teammate.
vi.mock('@app/features/teammate-sidebar/context/teammate-sidebar', () => ({
  useTeammateSidebar: () => undefined,
}));
vi.mock('@app/features/teammate-sidebar/views/teammate-header-face', () => ({
  TeammateHeaderFace: (props: { children: unknown }) => props.children,
}));
vi.mock('@app/features/teammate-sidebar/views/teammate-sidebar', () => ({
  TeammateSidebarProvider: (props: { children: unknown }) => props.children,
  TeammateSidebarFrame: (props: { children: unknown }) => props.children,
  TeammateSidebarToggle: () => null,
  useDmTeammate: () => () => undefined,
}));
vi.mock('@app/features/agent-work/views/dm-work', () => ({
  DmWorkProvider: (props: {
    isDirectMessage: boolean;
    participantIds: readonly string[];
    children: unknown;
  }) => {
    createComputed(() =>
      mocks.dmWork.push({
        direct: props.isDirectMessage,
        members: props.participantIds,
      })
    );
    return props.children;
  },
  DmWorkPanel: () => null,
  DmWorkToggle: () => null,
}));

vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => analytics,
}));
vi.mock('@channel/Channel/ChannelSurface', () => ({
  ChannelSurface: (props: {
    targetRequest?: ChannelTargetRequest;
    initialMessagesState?: unknown;
    ref?: (api: { getMessagesStateSnapshot: () => unknown }) => void;
    children?: JSX.Element;
  }) => {
    // The real surface navigates on each fresh request object; record them all.
    createComputed(() => mocks.requests.push(props.targetRequest));
    mocks.restoredMessages.push(props.initialMessagesState);
    props.ref?.({ getMessagesStateSnapshot: () => mocks.surfaceSnapshot });
    return props.children;
  },
  ChannelMessages: () => null,
}));
vi.mock('@app/components/view-shell', () => ({
  ViewShell: { TopBar: mocks.pass },
}));
vi.mock('@app/features/chat/ChatWithAgentButton', () => ({
  ChatWithAgentButton: () => null,
  openChatWithAgent: vi.fn(),
}));
vi.mock('@channel/Attachments/ChannelAttachmentsTab', () => ({
  ChannelAttachmentsTab: () => null,
}));
vi.mock('@channel/Bots/use-channel-bot-management', () => ({
  useChannelBotManagement: () => ({
    enabled: () => false,
    openCreateBot: vi.fn(),
    openBot: vi.fn(),
    inviteFocusRequest: () => undefined,
  }),
}));
vi.mock('@channel/Call/CallContext', () => ({
  useCallContextOptional: () => undefined,
}));
vi.mock('@channel/Call/CallEventSync', () => ({ CallEventSync: () => null }));
vi.mock('@channel/Call/ChannelCallAutoJoin', () => ({
  ChannelCallAutoJoin: (props: { pendingJoinCall: () => boolean }) => {
    createComputed(() => {
      if (props.pendingJoinCall()) mocks.joinRequested = true;
    });
    return null;
  },
}));
vi.mock('@channel/Call/ChannelCallButton', () => ({
  ChannelCallButton: () => null,
}));
vi.mock('@channel/Call/ChannelCallTab', () => ({
  ChannelCallTab: (props: { callId?: string }) => {
    createComputed(() => mocks.callTabIds.push(props.callId));
    return null;
  },
}));
vi.mock('@channel/Call/use-call', () => ({
  useCall: () => ({ isInThisChannel: () => false }),
}));
vi.mock('@channel/Calls/ChannelCallsTab', () => ({
  ChannelCallsTab: () => null,
}));
vi.mock('@channel/components/ChannelTopIcon', () => ({
  ChannelTitleIcon: () => null,
}));
vi.mock('@channel/Participants/ChannelParticipantsTab', () => ({
  ChannelParticipantsTab: () => null,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalBlockOrchestrator: () => orchestrator,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitDisplayName: () => {},
  useSplitPanelOrThrow: () => ({
    splitHotkeyScope: 'test-scope',
    handle: {
      currentEntryState: () => mocks.entryState,
      lastNavigationCause: () => mocks.navigationCause,
      registerEntryStateCaptor: (key: string, getter: () => unknown) => {
        mocks.captors.set(key, getter);
        return () => mocks.captors.delete(key);
      },
    },
  }),
}));
vi.mock('@solid-primitives/resize-observer', () => ({
  createElementSize: () => ({ width: 0, height: 0 }),
}));
vi.mock('@ui/components/Tabs', () => ({ Tabs: () => null }));
vi.mock(import('@core/context/channels'), async (importOriginal) => ({
  channelMemberIds: (await importOriginal()).channelMemberIds,
  useChannel: () => () => mocks.channel,
  useChannelCanCall: () => () => true,
  useChannelName: () => () => 'channel-name',
  useChannelType: () => () => mocks.channel?.channelType ?? 'private',
}));
vi.mock('@queries/channel/channel-participants', () => ({
  useChannelParticipantsQuery: () => ({ isSuccess: false, data: undefined }),
}));
// Keep the orchestrator's registry real without pulling every block definition.
vi.mock('@core/constant/allBlocks', () => ({
  blocks: {},
  resolveBlockAlias: (type: string) => type,
}));
// Live viewer indicators open the shared connection's socket, which jsdom
// rejects; the top bar they belong to is the host's, not this test's subject.
vi.mock('../ChannelTopBarLiveIndicators', () => ({
  ChannelLiveIndicators: () => null,
}));
vi.mock('@channel/Call/use-callkit', () => ({
  isNativeCallEnabled: () => mocks.native,
}));
vi.mock('../use-channel-tab-items', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../use-channel-tab-items')>()),
  useChannelTabItems: () => () => [],
}));

import { ChannelDetail } from '../ChannelDetail';

const CHANNEL_ID = 'channel-1';

const navigate = async (params: Record<string, string>) => {
  const handle = await orchestrator.getBlockHandle(CHANNEL_ID, 'channel');
  await handle?.goToLocationFromParams(params);
};

const messageRequests = () =>
  mocks.requests.filter(
    (request): request is Extract<ChannelTargetRequest, { kind: 'message' }> =>
      request?.kind === 'message'
  );

beforeEach(() => {
  analytics.track.mockClear();
  mocks.requests.length = 0;
  mocks.joinRequested = false;
  mocks.native = false;
  mocks.channel = undefined;
  mocks.dmWork.length = 0;
  mocks.restoredMessages.length = 0;
  mocks.entryState = undefined;
  mocks.navigationCause = 'fresh';
  mocks.captors.clear();
  mocks.surfaceSnapshot = undefined;
  mocks.callTabIds.length = 0;
});
afterEach(cleanup);

describe('channel detail DM work', () => {
  // The REST list counted a DM's bot among its participants, and DM Work
  // decides whose work to show from every member; the directory keeps bots
  // apart, so the detail adds them back.
  it('hands DM Work every member of the DM, its bot included', () => {
    mocks.channel = directoryChannel(CHANNEL_ID, {
      channelType: 'direct_message',
      participants: [directoryParticipant('viewer')],
      botParticipants: [
        {
          botId: 'agent-bot',
          role: 'member',
          joinedAt: '2026-11-01T00:00:00+00:00',
          leftAt: null,
        },
      ],
    });
    render(() => (
      <ChannelDetail channelId={CHANNEL_ID}>{() => null}</ChannelDetail>
    ));
    expect(mocks.dmWork.at(-1)).toEqual({
      direct: true,
      members: ['viewer', 'bot|agent-bot'],
    });
  });
});

describe('channel detail navigation', () => {
  it('counts one open per channel shown', async () => {
    const view = render(() => (
      <ChannelDetail channelId={CHANNEL_ID}>{() => null}</ChannelDetail>
    ));
    await navigate({ message: 'message-1' });

    expect(analytics.track.mock.calls).toEqual([
      ['open_entity', { entityType: 'channel', entityId: CHANNEL_ID }],
    ]);
    view.unmount();
  });

  it('measures tab content against the height left after channel chrome', () => {
    const view = render(() => (
      <ChannelDetail channelId={CHANNEL_ID}>{() => null}</ChannelDetail>
    ));

    const content = view.container.querySelector('[data-channel-tab-content]');
    expect(content?.classList.contains('min-h-0')).toBe(true);
    expect(content?.classList.contains('flex-1')).toBe(true);
  });

  it('navigates the surface for every message link click, including a repeat', async () => {
    render(() => (
      <ChannelDetail channelId={CHANNEL_ID}>{() => null}</ChannelDetail>
    ));
    expect(mocks.requests).toEqual([undefined]);

    await navigate({ channel_message_id: 'message-1' });
    expect(messageRequests()).toEqual([
      { kind: 'message', messageId: 'message-1' },
    ]);

    // Clicking the same link again re-aims the target, so a released
    // highlight comes back rather than the second click doing nothing.
    await navigate({ channel_message_id: 'message-1' });
    expect(messageRequests()).toHaveLength(2);
    expect(messageRequests()[0]).not.toBe(messageRequests()[1]);

    await navigate({
      channel_message_id: 'reply-1',
      channel_thread_id: 'message-2',
    });
    expect(messageRequests().at(-1)).toEqual({
      kind: 'message',
      messageId: 'reply-1',
      threadId: 'message-2',
    });
  });

  it('keeps serving the host target when no navigation arrives', async () => {
    render(() => (
      <ChannelDetail
        channelId={CHANNEL_ID}
        target={{ kind: 'message', messageId: 'deep-link' }}
      >
        {() => null}
      </ChannelDetail>
    ));
    expect(messageRequests()).toEqual([
      { kind: 'message', messageId: 'deep-link' },
    ]);
  });

  it('sends call params to the call tab and joins only when asked', async () => {
    let activeTab: Accessor<ChannelTabId> | undefined;
    render(() => (
      <ChannelDetail channelId={CHANNEL_ID}>
        {() => {
          activeTab = useChannelTab().activeTab;
          return null;
        }}
      </ChannelDetail>
    ));
    expect(activeTab?.()).toBe(DEFAULT_CHANNEL_TAB);

    await navigate({ open_call_tab: 'true' });
    expect(activeTab?.()).toBe('call');
    expect(mocks.joinRequested).toBe(false);

    await navigate({ channel_message_id: 'message-1' });
    expect(activeTab?.()).toBe(DEFAULT_CHANNEL_TAB);

    await navigate({ join_call: 'true' });
    expect(activeTab?.()).toBe('call');
    expect(mocks.joinRequested).toBe(true);

    // A message target that arrives alongside a call param is kept, so
    // returning to Messages lands on it.
    await navigate({ open_call_tab: 'true', channel_message_id: 'message-2' });
    expect(activeTab?.()).toBe('call');
    expect(messageRequests().at(-1)).toEqual({
      kind: 'message',
      messageId: 'message-2',
    });
  });

  it.each([false, true])(
    'opens a session-bound waiting room without joining (native=%s)',
    async (native) => {
      mocks.native = native;
      render(() => (
        <ChannelDetail channelId={CHANNEL_ID}>{() => null}</ChannelDetail>
      ));
      const callId = '01991b2a-f4e0-7000-a000-111111111111';
      await navigate({ open_call_tab: callId });
      expect(mocks.callTabIds.at(-1)).toBe(callId);
      expect(mocks.joinRequested).toBe(false);

      if (!native) {
        await navigate({ open_call_tab: 'true' });
        expect(mocks.callTabIds.at(-1)).toBeUndefined();
        expect(mocks.joinRequested).toBe(false);
      }
    }
  );
});

describe('channel detail history', () => {
  const CAPTURED_MESSAGES = {
    scroll: {
      scrollOffset: 1200,
      isNearBottom: false,
      anchor: { key: 'read-message', offset: 40 },
    },
  };
  const DEEP_LINK: ChannelTargetRequest = {
    kind: 'message',
    messageId: 'deep-link',
  };
  const captured = (channelId: string) => ({
    'channel.detail': { channelId, messages: CAPTURED_MESSAGES },
  });
  const renderAt = (target?: ChannelTargetRequest) =>
    render(() => (
      <ChannelDetail channelId={CHANNEL_ID} target={target}>
        {() => null}
      </ChannelDetail>
    ));

  it.each(['history-back', 'history-forward'])(
    'returns to the captured position on %s instead of the entry target',
    (cause) => {
      mocks.navigationCause = cause;
      mocks.entryState = captured(CHANNEL_ID);
      renderAt(DEEP_LINK);
      expect(mocks.requests).toEqual([undefined]);
      expect(mocks.restoredMessages).toEqual([CAPTURED_MESSAGES]);
    }
  );

  it('jumps to the target of a fresh open even with captured state', () => {
    mocks.entryState = captured(CHANNEL_ID);
    renderAt(DEEP_LINK);
    expect(messageRequests()).toEqual([DEEP_LINK]);
    expect(mocks.restoredMessages).toEqual([undefined]);
  });

  it('ignores a position captured in another conversation', () => {
    mocks.navigationCause = 'history-back';
    mocks.entryState = captured('other-channel');
    renderAt(DEEP_LINK);
    expect(messageRequests()).toEqual([DEEP_LINK]);
    expect(mocks.restoredMessages).toEqual([undefined]);
  });

  it('keeps the entry target on history-back when no position was captured', () => {
    mocks.navigationCause = 'history-back';
    mocks.entryState = {
      'channel.detail': { channelId: CHANNEL_ID, messages: {} },
    };
    renderAt(DEEP_LINK);
    expect(messageRequests()).toEqual([DEEP_LINK]);
    expect(mocks.restoredMessages).toEqual([undefined]);
  });

  it('navigates to a target that changes after a restore', () => {
    mocks.navigationCause = 'history-back';
    mocks.entryState = captured(CHANNEL_ID);
    const [target, setTarget] = createSignal<ChannelTargetRequest | undefined>(
      DEEP_LINK
    );
    render(() => (
      <ChannelDetail channelId={CHANNEL_ID} target={target()}>
        {() => null}
      </ChannelDetail>
    ));
    expect(messageRequests()).toEqual([]);

    setTarget({ kind: 'message', messageId: 'next-link' });
    expect(messageRequests()).toEqual([
      { kind: 'message', messageId: 'next-link' },
    ]);
  });

  it('keeps the reader in place on Back between two entries of the conversation', () => {
    const [target, setTarget] = createSignal<ChannelTargetRequest | undefined>({
      kind: 'latest',
    });
    render(() => (
      <ChannelDetail channelId={CHANNEL_ID} target={target()}>
        {() => null}
      </ChannelDetail>
    ));
    const before = mocks.requests.length;

    // Forward to an entry the reader left at a message: no jump to it.
    mocks.navigationCause = 'history-forward';
    mocks.entryState = {
      'channel.detail': { channelId: CHANNEL_ID, targetKey: 'message-x::0' },
    };
    setTarget({ kind: 'message', messageId: 'message-x' });
    // Back to the entry left at latest: no jump to the bottom either.
    mocks.navigationCause = 'history-back';
    mocks.entryState = {
      'channel.detail': { channelId: CHANNEL_ID, targetKey: 'latest:0' },
    };
    setTarget({ kind: 'latest' });
    expect(mocks.requests.length).toBe(before);

    // A new target in a new entry (a search carried in after the Back).
    mocks.entryState = undefined;
    setTarget({ kind: 'message', messageId: 'message-y' });
    expect(messageRequests()).toEqual([
      { kind: 'message', messageId: 'message-y' },
    ]);
  });

  it('captures the position with its conversation for the history entry', () => {
    mocks.surfaceSnapshot = CAPTURED_MESSAGES;
    const view = renderAt();
    expect(mocks.captors.get('channel.detail')?.()).toEqual({
      channelId: CHANNEL_ID,
      messages: CAPTURED_MESSAGES,
      targetKey: ':0',
    });
    view.unmount();
    expect(mocks.captors.has('channel.detail')).toBe(false);
  });
});
