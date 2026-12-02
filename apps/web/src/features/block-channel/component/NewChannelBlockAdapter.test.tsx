import type { ChannelTargetRequest } from '@channel/Channel/ChannelSurface';
import { cleanup, render } from '@solidjs/testing-library';
import type { JSX } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  type BlockChannelProps,
  NewChannelBlockAdapter,
} from './NewChannelBlockAdapter';

const state = vi.hoisted(() => ({
  search: {} as { messageId: string; threadId: string; seek: string },
  navigate: (_params: Record<string, unknown>) => {},
  latest: () => {},
  entryState: undefined as Record<string, unknown> | undefined,
  navigationCause: 'fresh',
  snapshot: (): { activeTab?: string; prejoinCallId?: string } => ({}),
}));
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/split-router')>()),
  createSearchParams: () => [state.search],
}));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => undefined,
}));
vi.mock('@core/block', () => ({ useBlockId: () => 'channel' }));
vi.mock('@core/constant/allBlocks', () => ({
  blocks: {},
  resolveBlockAlias: (type: string) => type,
}));
vi.mock('@core/orchestrator', () => ({
  createMethodRegistration: (
    _handle: unknown,
    methods: {
      goToLocationFromParams: typeof state.navigate;
      goToLatest: typeof state.latest;
    }
  ) => {
    state.navigate = methods.goToLocationFromParams;
    state.latest = methods.goToLatest;
  },
}));
vi.mock('@core/signal/load', () => ({
  blockHandleSignal: { get: () => undefined },
}));
vi.mock('@core/signal/blockElement', () => ({
  blockHotkeyScopeSignal: { set: () => {} },
}));
vi.mock('@solidjs/router', () => ({
  useSearchParams: () => [{}, () => {}],
}));
vi.mock('@app/features/next-soup/actions', () => ({
  useBlockEntityCommands: () => {},
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useCanAutofocusSplitContent: () => false,
  useSplitPanelOrThrow: () => ({
    splitHotkeyScope: 'split',
    handle: {
      currentEntryState: () => state.entryState,
      lastNavigationCause: () => state.navigationCause,
      registerEntryStateCaptor: (
        _key: string,
        capture: typeof state.snapshot
      ) => {
        state.snapshot = capture;
        return () => {};
      },
    },
  }),
}));
vi.mock('@components/app/useNavigatedFromJK', () => ({
  useNavigatedFromJK: () => ({ navigatedFromJK: () => false }),
}));
vi.mock('@channel/Call/CallContext', () => ({
  useCallContextOptional: () => undefined,
}));
vi.mock('@channel/Bots/use-channel-bot-management', () => ({
  useChannelBotManagement: () => ({}),
}));
vi.mock('@app/features/chat/ChatWithAgentButton', () => ({}));
vi.mock('@channel/Attachments/ChannelAttachmentsTab', () => ({}));
vi.mock('@channel/views/pending-direct-message', () => ({}));
vi.mock('@channel/Call/CallEventSync', () => ({}));
vi.mock('@channel/Call/ChannelCallAutoJoin', () => ({}));
vi.mock('@channel/Call/ChannelCallButton', () => ({}));
vi.mock('@channel/Call/ChannelCallTab', () => ({}));
vi.mock('@channel/Call/use-call', () => ({}));
vi.mock('@channel/Calls/ChannelCallsTab', () => ({}));
vi.mock('@channel/Channel/ChannelTopBarLiveIndicators', () => ({}));
vi.mock('@channel/Participants/ChannelParticipantsTab', () => ({}));
vi.mock('@channel/channel-invite-button', () => ({}));
vi.mock('@channel/channel-picture', () => ({}));
vi.mock('@components/app/split-layout/components/SplitFileMenu', () => ({}));
vi.mock('@components/app/split-layout/components/SplitLabel', () => ({}));
vi.mock('@components/app/split-layout/components/SplitHeader', () => ({}));
vi.mock('@core/context/channels', () => ({
  useChannel: () => () => undefined,
  useChannelCanCall: () => () => true,
}));
vi.mock('@core/context/user', () => ({}));
// None of these channels is a DM with an agent teammate.
vi.mock('@app/features/teammate-sidebar/context/teammate-sidebar', () => ({
  useTeammateSidebar: () => undefined,
}));
vi.mock('@app/features/teammate-sidebar/views/teammate-sidebar', () => ({
  TeammateSidebarProvider: (props: { children: JSX.Element }) => props.children,
  TeammateSidebarFrame: (props: { children: JSX.Element }) => props.children,
  TeammateSidebarToggle: () => null,
  useDmTeammate: () => () => undefined,
}));
vi.mock('@queries/call/call', () => ({}));
vi.mock('@queries/channel/channel-participants', () => ({}));
vi.mock('@entity', () => ({}));
vi.mock('@ui', () => ({
  cn: (...values: string[]) => values.join(' '),
}));
vi.mock('@channel/Channel/use-channel-tab-items', () => ({
  normalizeChannelTab: (tab: string) => tab,
}));
vi.mock('./Top', () => ({}));
// Observe the real adapter's requests without mounting the timeline/chrome.
vi.mock('@channel/Channel/ChannelSurface', () => ({
  ChannelSurface: (props: {
    targetRequest?: ChannelTargetRequest;
    initialMessagesState?: unknown;
  }) => (
    <>
      <output>{JSON.stringify(props.targetRequest)}</output>
      <pre>{JSON.stringify(props.initialMessagesState)}</pre>
    </>
  ),
  ChannelMessages: () => null,
}));
beforeEach(() => {
  state.entryState = undefined;
  state.navigationCause = 'fresh';
});
afterEach(cleanup);

function setup(
  props: BlockChannelProps = {},
  routeMessageId = 'route-message'
) {
  const [search, setSearch] = createStore({
    messageId: routeMessageId,
    threadId: '',
    seek: routeMessageId ? 'first' : '',
  });
  state.search = search;
  const view = render(() => <NewChannelBlockAdapter {...props} />);
  const read = (selector: string) => {
    const text = view.container.querySelector(selector)!.textContent;
    return text ? JSON.parse(text) : undefined;
  };
  return {
    setSearch,
    target: () => read('output'),
    restoredMessages: () => read('pre'),
  };
}

/** Opened from a message mention in another pane, with no route target. */
const openedAtMessage = () =>
  setup({ channel_message_id: 'opened-at-message' }, '');

const CAPTURED_MESSAGES = {
  scroll: {
    scrollOffset: 1200,
    isNearBottom: false,
    anchor: { key: 'read-message', offset: 40 },
  },
};

it('clears a route-owned channel target and accepts the next request', () => {
  const { setSearch, target } = setup();
  expect(target()).toEqual({ kind: 'message', messageId: 'route-message' });
  setSearch({ messageId: '', seek: '' });
  expect(target()).toBeUndefined();
  setSearch({ messageId: 'reply', threadId: 'thread', seek: 'next' });
  expect(target()).toEqual({
    kind: 'message',
    messageId: 'reply',
    threadId: 'thread',
  });
});

it.each(['message', 'latest'] as const)(
  'preserves an imperative %s request across Home route cleanup',
  (kind) => {
    const { setSearch, target } = setup();
    if (kind === 'message')
      state.navigate({ channel_message_id: 'mention-message' });
    else state.latest();
    setSearch({ messageId: '', seek: '' });
    expect(target()).toEqual(
      kind === 'message'
        ? { kind: 'message', messageId: 'mention-message' }
        : { kind: 'latest' }
    );
    setSearch({ messageId: 'new-route-message', seek: 'next' });
    expect(target()).toEqual({
      kind: 'message',
      messageId: 'new-route-message',
    });
    setSearch({ messageId: '', seek: '' });
    expect(target()).toBeUndefined();
  }
);

it.each(['history-back', 'history-forward'] as const)(
  'returns to the captured position on %s instead of the entry target',
  (cause) => {
    state.navigationCause = cause;
    state.entryState = { 'channel.state': { messages: CAPTURED_MESSAGES } };
    const { target, restoredMessages } = openedAtMessage();
    expect(target()).toBeUndefined();
    expect(restoredMessages()).toEqual(CAPTURED_MESSAGES);
  }
);

it('returns to the captured position over a route target on history-back', () => {
  state.navigationCause = 'history-back';
  state.entryState = { 'channel.state': { messages: CAPTURED_MESSAGES } };
  const { target, restoredMessages } = setup();
  expect(target()).toBeUndefined();
  expect(restoredMessages()).toEqual(CAPTURED_MESSAGES);
});

it('jumps to the target of a fresh open even with captured state', () => {
  state.navigationCause = 'fresh';
  state.entryState = { 'channel.state': { messages: CAPTURED_MESSAGES } };
  const { target, restoredMessages } = openedAtMessage();
  expect(target()).toEqual({ kind: 'message', messageId: 'opened-at-message' });
  expect(restoredMessages()).toBeUndefined();
});

it('keeps the entry target on history-back when no position was captured', () => {
  state.navigationCause = 'history-back';
  const { target, restoredMessages } = openedAtMessage();
  expect(target()).toEqual({ kind: 'message', messageId: 'opened-at-message' });
  expect(restoredMessages()).toBeUndefined();
});

it('keeps the reader in place on Back between two entries of the channel', () => {
  const { setSearch, target } = setup();
  expect(target()).toEqual({ kind: 'message', messageId: 'route-message' });

  // The same split key, so no remount: only the route changes, to an entry
  // the reader left at that same target.
  state.navigationCause = 'history-back';
  state.entryState = {
    'channel.state': { routeTarget: 'earlier-entry::second' },
  };
  setSearch({ messageId: 'earlier-entry', seek: 'second' });
  expect(target()).toEqual({ kind: 'message', messageId: 'route-message' });
});

it('follows a search carried into the pane after a Back', () => {
  const { setSearch, target } = setup();
  // A carried search keeps the pane's history cause but lands on a new
  // entry (or a new seek), which no captured state matches.
  state.navigationCause = 'history-back';
  state.entryState = undefined;
  setSearch({ messageId: 'search-hit', seek: 'new-request' });
  expect(target()).toEqual({ kind: 'message', messageId: 'search-hit' });

  // A search replacing an entry the reader had left still navigates.
  state.entryState = {
    'channel.state': { routeTarget: 'search-hit::new-request' },
  };
  setSearch({ messageId: 'next-hit', seek: 'next-request' });
  expect(target()).toEqual({ kind: 'message', messageId: 'next-hit' });
});

it('keeps the selected waiting-room session in channel navigation state', () => {
  setup();
  const callId = '01991b2a-f4e0-7000-a000-111111111111';
  state.navigate({ open_call_tab: callId });
  expect(state.snapshot()).toMatchObject({
    activeTab: 'call',
    prejoinCallId: callId,
  });

  const snapshot = state.snapshot();
  cleanup();
  state.entryState = { 'channel.state': snapshot };
  setup({}, '');
  expect(state.snapshot()).toMatchObject({
    activeTab: 'call',
    prejoinCallId: callId,
  });

  state.navigate({ open_call_tab: 'true' });
  expect(state.snapshot().prejoinCallId).toBeUndefined();
});
