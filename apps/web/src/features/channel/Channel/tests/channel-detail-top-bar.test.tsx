import type { ChannelEntity } from '@entity';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, For, type JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  pass: (props: { children?: JSX.Element }) => props.children,
  channel: (): ChannelEntity | undefined => undefined,
  find: vi.fn(),
  touch: false,
  closeFocusKept: false,
}));

vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));
vi.mock('@core/component/ContextMenu', () => ({
  MenuItem: (props: { text: string; onClick: () => void }) => (
    <button type="button" onClick={props.onClick}>
      {props.text}
    </button>
  ),
}));

// The agent screen's DM button has its own tests (agent-screen/dm-screen-button).
vi.mock('@app/features/agent-screen/dm-screen-button', () => ({
  DmScreenButton: () => null,
  useDmScreenHarnessId: () => () => undefined,
}));
vi.mock('@app/components/view-shell', () => ({
  ViewShell: { TopBar: mocks.pass },
  useViewTabHotkeys: () => {},
}));
vi.mock('@app/features/chat/ChatWithAgentButton', () => ({
  ChatWithAgentButton: (props: {
    entity: { id: string; name: string; channelType: string };
    label?: string;
  }) => (
    <button
      type="button"
      data-entity={`${props.entity.id}:${props.entity.name}:${props.entity.channelType}`}
    >
      {props.label}
    </button>
  ),
  ChatWithAgentIcon: () => null,
  openChatWithAgent: vi.fn(),
}));
vi.mock('@app/features/next-soup/actions', () => ({
  toSingleEntityActionListState: () => ({}),
}));
vi.mock('@app/features/soup/entity-notifications', () => ({
  withEntityNotifications: (entity: ChannelEntity) => entity,
}));
// The dropdown's own contents are the soup menu's concern; this test is about
// the top bar offering it at all.
vi.mock('@app/features/soup/SoupEntityActionsDropdown', () => ({
  SoupEntityActionsDropdown: (props: {
    entity: ChannelEntity;
    triggerProps?: { 'aria-label'?: string };
    extraItems?: JSX.Element;
    onCloseAutoFocus?: (event: Event) => void;
  }) => {
    // Choosing an item closes the menu, which then offers to refocus its trigger.
    const close = () => {
      const event = new Event('focusout', { cancelable: true });
      props.onCloseAutoFocus?.(event);
      mocks.closeFocusKept = event.defaultPrevented;
    };
    return (
      <>
        <button type="button" aria-label={props.triggerProps?.['aria-label']}>
          {props.entity.id}
        </button>
        <div role="menu" aria-hidden="true" onClick={close}>
          {props.extraItems}
        </div>
      </>
    );
  },
}));
vi.mock('@app/features/soup/SoupEntityActionsSheet', () => ({
  SoupEntityActionsSheet: (props: {
    extraActions: { id: string; label: string; onClick: () => void }[];
  }) => (
    <div role="menu">
      <For each={props.extraActions}>
        {(action) => (
          <button type="button" onClick={action.onClick}>
            {action.label}
          </button>
        )}
      </For>
    </div>
  ),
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
  ChannelCallAutoJoin: () => null,
}));
vi.mock('@channel/Call/ChannelCallButton', () => ({
  ChannelCallButton: () => <button type="button">Call</button>,
}));
vi.mock('@channel/Call/ChannelCallTab', () => ({ ChannelCallTab: () => null }));
vi.mock('../../Call/views/ActiveCallHeader', () => ({
  ActiveCallHeader: () => null,
  JoinableCallStatus: () => null,
}));
vi.mock('@channel/Call/use-call', () => ({
  useCall: () => ({ isInThisChannel: () => false }),
}));
vi.mock('@channel/Calls/ChannelCallsTab', () => ({
  ChannelCallsTab: () => null,
}));
vi.mock('@channel/channel-invite-button', () => ({
  ChannelInviteButton: () => <button type="button">Invite</button>,
}));
vi.mock('@channel/components/ChannelTopIcon', () => ({
  ChannelTitleIcon: () => null,
}));
vi.mock('@channel/Participants/ChannelParticipantsTab', () => ({
  ChannelParticipantsTab: () => null,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalBlockOrchestrator: () => ({}),
  useGlobalNotificationSource: () => ({}),
}));
vi.mock(
  '@app/components/priority-collapse/PriorityCollapseOverflowSensor',
  () => ({
    createPriorityCollapseController: () => ({
      setRow: () => {},
      collapser: undefined,
    }),
    PriorityCollapseOverflowSensor: mocks.pass,
  })
);
// Not a DM with an agent teammate: no Clone brain.
vi.mock('@app/features/settings/views/team-agent-dm-status', () => ({
  useDmCloneBrainAgent: () => () => undefined,
  TeamAgentDmStatusChip: () => null,
  TeamAgentDmBanner: () => null,
}));
vi.mock('@app/components/priority-collapse/createPriorityCollapser', () => ({
  useRegisterPriorityCollapseItem: () => () => false,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitDisplayName: () => {},
  useSplitPanel: () => undefined,
  useSplitPanelOrThrow: () => ({ splitHotkeyScope: 'test-scope' }),
}));
vi.mock('@core/constant/allBlocks', () => ({
  blocks: {},
  resolveBlockAlias: (type: string) => type,
}));
vi.mock('@core/context/channels', () => ({
  useChannel: () => () => ({
    id: 'channel-1',
    name: 'Design',
    channelType: 'private',
    agentDm: null,
  }),
  useChannelName: () => () => 'Design',
  useChannelType: () => () => 'private',
}));
vi.mock('@queries/channel/channel-participants', () => ({
  useChannelParticipantsQuery: () => ({ isSuccess: false, data: undefined }),
}));
vi.mock('../ChannelSurface', () => ({
  ChannelSurface: mocks.pass,
  ChannelMessages: () => null,
  useChannelFind: () => mocks.find,
}));
vi.mock('../ChannelTabContext', () => ({
  ChannelTabProvider: mocks.pass,
  useChannelTab: () => ({
    activeTab: () => 'messages',
    setActiveTab: () => {},
  }),
}));
vi.mock('../ChannelTopBarLiveIndicators', () => ({
  ChannelLiveIndicators: () => null,
}));
vi.mock('../channel-entity', () => ({
  useChannelEntity: () => () => mocks.channel(),
}));
vi.mock('../use-channel-tab-items', () => ({
  canUseInlineCallTab: () => false,
  normalizeChannelTab: (tab: string) => tab,
  useChannelTabItems: () => () => [],
}));

import { ChannelDetailTopBar } from '../ChannelDetail';

const CHANNEL: ChannelEntity = {
  id: 'channel-1',
  type: 'channel',
  name: 'Design',
  ownerId: 'owner',
  channelType: 'private',
};

const [resolved, setResolved] = createSignal<ChannelEntity | undefined>();
mocks.channel = resolved;

beforeEach(() => {
  setResolved(CHANNEL);
  mocks.touch = false;
  mocks.closeFocusKept = false;
  mocks.find.mockClear();
});
afterEach(cleanup);

/**
 * Every surface that opens a conversation composes this one top bar, so the
 * title menu must come from the bar rather than from each host. Home supplies
 * breadcrumbs through `leading`; Chat lets the bar render its own title.
 */
describe('channel top bar title menu', () => {
  it('offers the conversation actions beside its own title', async () => {
    render(() => <ChannelDetailTopBar channelId="channel-1" />);

    const actions = await screen.findByLabelText('Channel actions');
    expect(actions.textContent).toBe('channel-1');
  });

  it('offers the same actions beside a host-supplied leading slot', async () => {
    render(() => (
      <ChannelDetailTopBar
        channelId="channel-1"
        leading={<span data-testid="breadcrumbs">Home / Design</span>}
      />
    ));

    const actions = await screen.findByLabelText('Channel actions');
    expect(actions.textContent).toBe('channel-1');
    expect(actions.parentElement).toBe(
      screen.getByTestId('breadcrumbs').parentElement
    );
  });

  it('waits for the conversation rather than showing an empty menu', async () => {
    setResolved(undefined);
    render(() => <ChannelDetailTopBar channelId="channel-1" />);
    expect(screen.queryByLabelText('Channel actions')).toBeNull();

    setResolved(CHANNEL);

    expect(await screen.findByLabelText('Channel actions')).toBeTruthy();
  });
});

/** The header's actions read Ask Macro, Invite, then Call, left to right. */
describe('channel top bar actions', () => {
  it('offers Ask Macro on this channel before Invite and Call', async () => {
    render(() => <ChannelDetailTopBar channelId="channel-1" />);

    const askMacro = await screen.findByRole('button', { name: 'Ask Macro' });
    expect(askMacro.dataset.entity).toBe('channel-1:Design:private');

    const order = ['Ask Macro', 'Invite', 'Call'].map((name) =>
      screen.getByRole('button', { name })
    );
    for (const [before, after] of [
      [order[0], order[1]],
      [order[1], order[2]],
    ]) {
      expect(
        before.compareDocumentPosition(after) & Node.DOCUMENT_POSITION_FOLLOWING
      ).toBeTruthy();
    }
  });
});

/** Find in the channel is in its menu, the only way to it on touch. */
describe('channel top bar find', () => {
  it.each([
    { device: 'desktop', touch: false },
    { device: 'touch', touch: true },
  ])('offers Find in channel in the $device menu', async ({ touch }) => {
    mocks.touch = touch;
    render(() => <ChannelDetailTopBar channelId="channel-1" />);

    fireEvent.click(
      await screen.findByRole('button', {
        name: 'Find in channel',
        hidden: true,
      })
    );

    expect(mocks.find).toHaveBeenCalledOnce();
    // The desktop menu must not hand focus back to its trigger over the field.
    expect(mocks.closeFocusKept).toBe(!touch);
  });
});
