import type {
  EntityActionListState,
  EntityActionViewContext,
} from '@app/features/next-soup/actions';
import { openPropertyEditor } from '@app/features/property/editor/state/propertyEditor';
import { CHANNEL_ACTION_VIEW_CONTEXT } from '@channel/Channel/channel-actions';
import {
  consumeOpenInNewTabIntent,
  disarmOpenInNewTabIntent,
} from '@components/app/tab-layout/open-in-tab-intent';
import { waitForFrames } from '@core/util/sleep';
import type { EmailEntity, EntityData } from '@entity';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { DialogCloseReason, DialogHandle } from '@ui';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createSoupEntityActions } from './createSoupEntityActions';

const mocks = vi.hoisted(() => ({
  action: () => ({ canExecute: () => false, execute: () => {} }),
  open: vi.fn(
    async (
      _entity: unknown,
      _options: { channelNavigation?: string; channelReadScope?: string }
    ) => {}
  ),
  source: {},
  existingSplit: vi.fn<() => { id: string } | undefined>(() => undefined),
  tabManager: vi.fn<() => object | undefined>(() => undefined),
  openProjectAction: vi.fn(),
  canMute: false,
  settingsMenu: vi.fn<() => object | undefined>(() => undefined),
  snooze: vi.fn(),
  remind: vi.fn(),
  discardDraft: vi.fn(),
  share: vi.fn(),
  canShare: false,
  properties: [] as { id: string }[],
  restoreSoupFocus: vi.fn(async (_entityId?: string) => {}),
}));

vi.mock('@app/features/next-soup/actions', () => ({
  emailSenderBucket: () => undefined,
  makeAddSubtaskAction: mocks.action,
  makeArchiveSessionAction: mocks.action,
  makeBlockSenderAction: mocks.action,
  makeChannelPictureAction: mocks.action,
  makeCopyAction: mocks.action,
  makeCopyBranchNameAction: mocks.action,
  makeCopyEntityIdAction: mocks.action,
  makeCopyLinkAction: mocks.action,
  makeCreateReminderAction: () => ({
    canExecute: (entity: EntityData) => entity.type === 'email',
    executeWithSoup: mocks.remind,
  }),
  makeDeleteAction: mocks.action,
  makeDiscardDraftAction: () => ({
    canExecute: (entity: EntityData) =>
      entity.type === 'email' && entity.isDraft,
    executeWithSoup: mocks.discardDraft,
  }),
  makeDownloadAction: mocks.action,
  makeFavoriteAction: mocks.action,
  makeGithubLinkAction: mocks.action,
  makeMarkDoneAction: mocks.action,
  makeMarkNotDoneAction: mocks.action,
  makeMarkNotificationsReadAction: mocks.action,
  makeMarkReadAction: mocks.action,
  makeMarkSenderNoiseAction: mocks.action,
  makeMarkSenderSignalAction: mocks.action,
  makeMarkUnreadAction: mocks.action,
  makeMoveToProjectAction: mocks.action,
  makeMuteAction: () => ({
    canExecute: () => mocks.canMute,
    isMuted: () => false,
    menu: () => ({ label: 'mute', unmuteLabel: 'unmute' }),
    executeWithSoup: () => {},
    snooze: mocks.snooze,
  }),
  makeRemoveFromProjectAction: mocks.action,
  makeRenameAction: mocks.action,
  makeShareAction: () => ({
    canExecute: () => mocks.canShare,
    executeWithSoup: mocks.share,
  }),
  notificationSettingsMenuFor: mocks.settingsMenu,
}));
vi.mock(
  '@notifications/primitives/create-channel-notification-settings',
  () => ({ useChannelNotificationSettings: () => ({ enabled: () => false }) })
);
vi.mock(
  '@notifications/primitives/create-agent-session-notification-settings',
  () => ({
    createAgentSessionNotificationSettings: () => ({ enabled: () => false }),
  })
);
vi.mock('@app/features/projects/project-entity-actions', () => ({
  openProjectEntityAction: mocks.openProjectAction,
}));
vi.mock('@app/features/crm/crm-action-items', () => ({
  createCrmEntityActionItems: () => () => [],
}));
vi.mock('@app/features/next-soup/utils', () => ({
  markRowNotificationsSeenOnOpen: vi.fn(),
  openEntityInSplitFromUnifiedList: mocks.open,
  restoreSoupFocus: mocks.restoreSoupFocus,
}));
vi.mock('@app/features/property/editor/hooks/useAllProperties', () => ({
  useAllProperties: () => () => mocks.properties,
}));
vi.mock('@app/features/property/editor/state/propertyEditor', () => ({
  openPropertyEditor: vi.fn(),
}));
vi.mock('@app/lib/analytics/analytics-context', () => ({
  useAnalytics: () => ({ track: vi.fn() }),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@app/lib/i18n', () => ({ t: (key: string) => key }));
vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({
    getSplitByContent: mocks.existingSplit,
    canAppendSplit: () => true,
  }),
}));
vi.mock('@app/signal/tabLayout', () => ({
  globalTabManager: mocks.tabManager,
}));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => mocks.source,
}));
vi.mock('../entity-appearance/queries/access', () => ({
  useAppearanceEditAccess: () => () => false,
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@queries/team/teams', () => ({
  useIsTeamAdmin: () => () => false,
  useIsAdminOfTeammate: () => () => false,
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));

const channel = {
  type: 'channel',
  id: 'channel',
  name: 'General',
  unreadNotifications: [],
} as unknown as EntityData;

const openFromMenu = async (viewContext: EntityActionViewContext) => {
  const { buildActionGroups } = createSoupEntityActions();
  const item = buildActionGroups({} as EntityActionListState, [channel], {
    viewContext,
  })
    .flatMap((group) => group.items)
    .find(({ id }) => id === 'open-in-split');
  await item?.onClick();
};

beforeEach(() => {
  mocks.open.mockReset();
  mocks.existingSplit.mockReset();
  mocks.tabManager.mockReset();
  mocks.openProjectAction.mockReset();
  mocks.canMute = false;
  mocks.settingsMenu.mockReset();
  mocks.snooze.mockReset();
  mocks.remind.mockReset();
  mocks.discardDraft.mockReset();
  mocks.share.mockReset();
  mocks.canShare = false;
  mocks.properties = [];
  vi.mocked(openPropertyEditor).mockClear();
  mocks.restoreSoupFocus.mockClear();
});

afterEach(() => disarmOpenInNewTabIntent());

describe('Open in new split on a conversation', () => {
  it('opens a channel rail row at latest with its top-level read scope', async () => {
    await openFromMenu(CHANNEL_ACTION_VIEW_CONTEXT);

    expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
      channel,
      expect.objectContaining({
        openInNewSplit: true,
        notificationSource: mocks.source,
        channelNavigation: 'latest',
        channelReadScope: 'top-level',
      })
    );
  });

  it('keeps a row from another list aimed at its notification', async () => {
    await openFromMenu({
      supportsMarkDone: true,
      supportsOpenInNewSplit: true,
      senderBucket: undefined,
    });

    expect(mocks.open).toHaveBeenCalledOnce();
    const options = mocks.open.mock.calls[0]?.[1];
    expect(options?.channelNavigation).toBeUndefined();
    expect(options?.channelReadScope).toBeUndefined();
  });

  it('does not duplicate a split opened after the menu was built', async () => {
    const { buildActionGroups } = createSoupEntityActions();
    const action = buildActionGroups({} as EntityActionListState, [channel], {
      viewContext: CHANNEL_ACTION_VIEW_CONTEXT,
    })
      .flatMap((group) => group.items)
      .find(({ id }) => id === 'open-in-split');

    expect(action).toBeDefined();
    mocks.existingSplit.mockReturnValue({ id: 'existing' });
    await action?.onClick();

    expect(mocks.open).not.toHaveBeenCalled();
  });
});

describe('Open in new tab on a conversation', () => {
  it.each([true, false])(
    'opens another tab when the channel is open before the menu: %s',
    async (alreadyOpen) => {
      mocks.tabManager.mockReturnValue({});
      if (alreadyOpen) {
        mocks.existingSplit.mockReturnValue({ id: 'existing' });
      }
      mocks.open.mockImplementationOnce(async () => {
        expect(consumeOpenInNewTabIntent()).toEqual({ activate: true });
      });
      const { buildActionGroups } = createSoupEntityActions();
      const action = buildActionGroups({} as EntityActionListState, [channel], {
        viewContext: CHANNEL_ACTION_VIEW_CONTEXT,
      })
        .flatMap((group) => group.items)
        .find(({ id }) => id === 'open-in-tab');

      expect(action).toBeDefined();
      mocks.existingSplit.mockReturnValue({ id: 'existing' });
      await action?.onClick();

      expect(mocks.open).toHaveBeenCalledExactlyOnceWith(
        channel,
        expect.objectContaining({
          openInNewSplit: false,
          channelNavigation: 'latest',
          channelReadScope: 'top-level',
        })
      );
    }
  );
});

const project = (id: string, ownerId: string) =>
  ({ type: 'initiative', id, name: `Project ${id}`, ownerId }) as EntityData;

const clearSelection = vi.fn();
const menuItems = (entities: EntityData[]) =>
  createSoupEntityActions()
    .buildActionGroups(
      {
        selection: { clear: clearSelection },
      } as unknown as EntityActionListState,
      entities,
      {
        viewContext: {
          supportsMarkDone: false,
          supportsOpenInNewSplit: true,
          senderBucket: undefined,
        },
      }
    )
    .flatMap((group) => group.items);

describe('Project rows', () => {
  it('offers an owned project its rename, share and delete actions', async () => {
    const items = menuItems([project('a', 'user')]);

    expect(items.map(({ id }) => id)).toEqual(
      expect.arrayContaining(['open-in-split', 'rename', 'share', 'delete'])
    );
    await items.find(({ id }) => id === 'rename')?.onClick();
    await items.find(({ id }) => id === 'share')?.onClick();
    await items.find(({ id }) => id === 'delete')?.onClick();

    expect(mocks.openProjectAction.mock.calls).toEqual([
      [{ kind: 'rename', id: 'a', name: 'Project a' }],
      [{ kind: 'share', id: 'a' }],
      [{ kind: 'delete', ids: ['a'] }, { onDeleted: expect.any(Function) }],
    ]);
  });

  it("offers only sharing on someone else's project", () => {
    const ids = menuItems([project('a', 'someone')]).map(({ id }) => id);

    expect(ids).toContain('share');
    expect(ids).not.toContain('rename');
    expect(ids).not.toContain('delete');
  });

  it('deletes several owned projects together and drops single-project actions', async () => {
    const items = menuItems([project('a', 'user'), project('b', 'user')]);

    expect(items.map(({ id }) => id)).toEqual(['delete']);
    await items[0]?.onClick();

    expect(mocks.openProjectAction).toHaveBeenCalledExactlyOnceWith(
      { kind: 'delete', ids: ['a', 'b'] },
      { onDeleted: expect.any(Function) }
    );
    clearSelection.mockClear();
    mocks.openProjectAction.mock.calls[0]?.[1]?.onDeleted(['a']);
    expect(clearSelection).toHaveBeenCalledOnce();
  });

  it('keeps project actions off a selection mixing projects with other items', () => {
    expect(menuItems([project('a', 'user'), channel])).toEqual([]);
  });
});

describe('notification actions', () => {
  const groupOf = (id: string) => {
    const { buildActionGroups } = createSoupEntityActions();
    return buildActionGroups({} as EntityActionListState, [channel], {
      viewContext: CHANNEL_ACTION_VIEW_CONTEXT,
    }).find((group) => group.items.some((item) => item.id === id));
  };

  it('groups Mute with Notification Settings, apart from other actions', () => {
    mocks.canMute = true;
    mocks.settingsMenu.mockReturnValue({});

    expect(groupOf('mute')?.items.map(({ id }) => id)).toEqual([
      'mute',
      'notification-settings',
    ]);
  });

  it('leaves Mute with the other actions without Notification Settings', () => {
    mocks.canMute = true;

    expect(groupOf('mute')?.id).toBe('middle');
  });
});

describe('dialogs a row menu opens', () => {
  const thread = {
    type: 'email',
    id: 'thread',
    name: 'Lunch?',
  } as unknown as EntityData;
  const closedAs = (reason: DialogCloseReason): DialogHandle => ({
    id: 'dialog',
    isOpen: () => false,
    close: () => false,
    closed: Promise.resolve({ id: 'dialog', reason }),
  });
  const itemOf = (
    entity: EntityData,
    id: string,
    list: Partial<EntityActionListState> = {}
  ) => {
    const { buildActionGroups } = createSoupEntityActions();
    return buildActionGroups(list as EntityActionListState, [entity], {
      viewContext: CHANNEL_ACTION_VIEW_CONTEXT,
    })
      .flatMap((group) => group.items)
      .find((item) => item.id === id);
  };

  it('gives the list the keyboard back once Remind me is dismissed', async () => {
    const restoreFocus = vi.fn();
    mocks.remind.mockResolvedValue(closedAs('dismissed'));

    await itemOf(thread, 'create-reminder', { restoreFocus })?.onClick();

    await vi.waitFor(() =>
      expect(restoreFocus).toHaveBeenCalledExactlyOnceWith('thread')
    );
    expect(mocks.restoreSoupFocus).not.toHaveBeenCalled();
  });

  it('gives the list the keyboard back once a custom mute is dismissed', async () => {
    const restoreFocus = vi.fn();
    mocks.canMute = true;
    mocks.snooze.mockReturnValue(closedAs('dismissed'));

    itemOf(channel, 'mute', { restoreFocus })?.muteMenu?.onSnooze();

    expect(mocks.snooze).toHaveBeenCalledExactlyOnceWith([channel], undefined);
    await vi.waitFor(() =>
      expect(restoreFocus).toHaveBeenCalledExactlyOnceWith('channel')
    );
  });

  it('gives the list the keyboard back once a Share dialog for one row is dismissed', async () => {
    const restoreFocus = vi.fn();
    mocks.canShare = true;
    mocks.share.mockResolvedValue(closedAs('dismissed'));

    await itemOf(thread, 'share', { restoreFocus })?.onClick();

    await vi.waitFor(() =>
      expect(restoreFocus).toHaveBeenCalledExactlyOnceWith('thread')
    );
  });

  it('gives the list the keyboard back once a task property editor closes', async () => {
    const restoreFocus = vi.fn();
    const task = {
      type: 'document',
      id: 'task',
      name: 'Ship it',
      fileType: 'md',
      subType: { type: 'task' },
    } as unknown as EntityData;
    mocks.properties = [{ id: SYSTEM_PROPERTY_IDS.STATUS }];

    await itemOf(task, `set-${SYSTEM_PROPERTY_IDS.STATUS}`, {
      restoreFocus,
    })?.onClick();
    const [, , , options] = vi.mocked(openPropertyEditor).mock.calls[0];
    await options?.restoreFocus?.();

    await vi.waitFor(() =>
      expect(restoreFocus).toHaveBeenCalledExactlyOnceWith('task')
    );
    expect(mocks.restoreSoupFocus).not.toHaveBeenCalled();
  });

  it('finds a Soup view by its split when the list has no focus of its own', async () => {
    mocks.remind.mockResolvedValue(closedAs('dismissed'));

    await itemOf(thread, 'create-reminder')?.onClick();

    await vi.waitFor(() =>
      expect(mocks.restoreSoupFocus).toHaveBeenCalledExactlyOnceWith('thread')
    );
  });

  it('leaves focus alone when the dialog closed with its host', async () => {
    const restoreFocus = vi.fn();
    const dialog = closedAs('host-disposed');
    mocks.remind.mockResolvedValue(dialog);

    await itemOf(thread, 'create-reminder', { restoreFocus })?.onClick();
    await dialog.closed;
    await waitForFrames(3);

    expect(restoreFocus).not.toHaveBeenCalled();
  });
});

describe('Discard draft in a row menu', () => {
  const thread = {
    type: 'email',
    id: 'thread',
    name: 'Lunch?',
    ownerId: 'user',
    isRead: true,
    isDraft: false,
    isImportant: false,
    done: false,
  } satisfies EmailEntity;
  const groupsFor = (entity: EmailEntity, list: EntityActionListState) =>
    createSoupEntityActions().buildActionGroups(list, [entity], {
      viewContext: CHANNEL_ACTION_VIEW_CONTEXT,
    });

  it('lists Discard draft among the destructive actions of a thread with a draft, acting on that row', async () => {
    const list = {} as EntityActionListState;
    const draft = { ...thread, isDraft: true };
    const deleteGroup = groupsFor(draft, list).find(
      (group) => group.id === 'delete'
    );
    const discard = deleteGroup?.items.find(
      (item) => item.id === 'discard-draft'
    );

    expect(discard?.destructive).toBe(true);
    await discard?.onClick();
    expect(mocks.discardDraft).toHaveBeenCalledExactlyOnceWith([draft], list);
  });

  it('leaves it out for a thread without a draft', () => {
    const items = groupsFor(thread, {} as EntityActionListState).flatMap(
      (group) => group.items
    );

    expect(items.map((item) => item.id)).not.toContain('discard-draft');
  });
});
