import type { BlockTool } from '@components/app/block-tool';
import type { SplitFileMenuProps } from '@components/app/split-layout/components/SplitFileMenu';
import type { SplitFileMenuActionGroups } from '@components/app/split-layout/context';
import { Permissions } from '@core/component/SharePermissions';
import type { EntityData } from '@entity';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@solidjs/testing-library';
import { type Accessor, createSignal, useContext } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SplitPanelContext, type SplitPanelContextType } from '../context';
import { SplitFileMenu } from './SplitFileMenu';

const mocks = vi.hoisted(() => ({
  touch: true,
  rename: vi.fn(),
  setPicture: vi.fn(),
  removePicture: vi.fn(),
  unavailableAction: () => ({ canExecute: () => false, execute: () => {} }),
  canMute: false,
  settingsMenu: vi.fn<() => object | undefined>(() => undefined),
  titleActions: vi.fn(),
}));

vi.mock('@app/features/next-soup/actions', () => ({
  makeAddTagAction: mocks.unavailableAction,
  makeCopyEntityIdAction: mocks.unavailableAction,
  makeCopyLinkAction: mocks.unavailableAction,
  makeCreateReminderAction: mocks.unavailableAction,
  makeFavoriteAction: mocks.unavailableAction,
  makeMuteAction: () => ({
    canExecute: () => mocks.canMute,
    isMuted: () => false,
    menu: () => ({ label: 'mute', unmuteLabel: 'unmute' }),
    execute: () => {},
  }),
  notificationSettingsMenuFor: mocks.settingsMenu,
}));
vi.mock(
  '@notifications/primitives/create-channel-notification-settings',
  () => ({ useChannelNotificationSettings: () => ({ enabled: () => false }) })
);
vi.mock('@app/features/entity/bulk-edit/BulkEditEntityModal', () => ({
  openBulkEditModal: vi.fn(),
}));
vi.mock('@app/features/entity/bulk-edit/moved-to-folder-toast', () => ({
  toastMovedToFolder: vi.fn(),
}));
vi.mock('@app/features/entity-appearance/appearance-menu', () => ({
  EntityAppearanceMenu: () => null,
}));
vi.mock('@app/features/entity-appearance/entity-appearance', () => ({
  useChangeEntityIcon: () => vi.fn(),
}));
vi.mock('@app/features/projects/projects', () => ({
  ProjectAssignmentDialog: () => null,
}));
vi.mock('@app/features/property/tags/EntityTagSubmenu', () => ({
  EntityTagSubmenu: () => null,
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: false }),
}));
vi.mock('@app/lib/i18n', () => ({ t: (key: string) => key }));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({}),
}));
vi.mock('@core/component/FileList/useItemOperations', () => ({
  useItemOperations: () => ({ copyItem: vi.fn() }),
}));
vi.mock('@core/context/quickAccess', () => ({
  useQuickAccess: () => ({ getById: () => undefined }),
}));
vi.mock('@core/hotkey/utils', () => ({
  getActiveCommandByToken: () => undefined,
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));
vi.mock('../layout', () => ({
  useSplitLayout: () => ({ replaceOrInsertSplit: vi.fn() }),
}));
vi.mock('../layoutUtils', () => ({
  returnSplitToRecentListView: vi.fn(),
  useSplitPanelOrThrow: () => useContext(SplitPanelContext),
  useSplitDisplayName: () => undefined,
}));

const Icon = () => <svg />;

// A channel's title menu tools: three in the same section, passed the way
// headers pass them, as a JSX array literal that is rebuilt on every read.
const channelTools = (): BlockTool[] => [
  {
    group: 'file',
    label: () => 'Rename',
    icon: Icon,
    action: mocks.rename,
  },
  {
    group: 'file',
    label: () => 'Set channel picture',
    icon: Icon,
    action: mocks.setPicture,
  },
  {
    group: 'file',
    label: () => 'Remove channel picture',
    icon: Icon,
    action: mocks.removePicture,
  },
];

const renderMenu = (
  entity?: EntityData,
  options?: {
    ops?: SplitFileMenuProps['ops'];
    mobileActionGroups?: SplitFileMenuProps['mobileActionGroups'];
  }
) => {
  const [openMenu, setOpenMenu] = createSignal<() => void>();
  const [displayName, setDisplayName] = createSignal('General');
  const panel = {
    handle: { displayName, setDisplayName },
    titleFileMenuTrigger: openMenu,
    setTitleFileMenuTrigger: (value: Accessor<() => void> | undefined) => {
      setOpenMenu(() => value?.());
    },
    setTitleFileMenuActions: mocks.titleActions,
  } as unknown as SplitPanelContextType;
  render(() => (
    <SplitPanelContext.Provider value={panel}>
      <SplitFileMenu
        id="channel"
        itemType="channel"
        name="General"
        ops={options?.ops ?? []}
        tools={channelTools()}
        entityKind="channel"
        entity={entity}
        permissions={Permissions.OWNER}
        mobileActionGroups={options?.mobileActionGroups}
      />
    </SplitPanelContext.Provider>
  ));
  return { open: () => openMenu()?.() };
};

const rowLabels = () =>
  screen
    .getAllByRole('button')
    .map((row) => row.textContent?.trim())
    .filter(Boolean);

// The copy rows every split menu adds, then the channel tools.
const MENU_ROWS = [
  'entityActions.copyLink',
  'entityActions.copyId',
  'Rename',
  'Set channel picture',
  'Remove channel picture',
];

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  vi.unstubAllGlobals();
  mocks.touch = true;
  mocks.canMute = false;
  mocks.settingsMenu.mockReset();
});

describe('SplitFileMenu tools', () => {
  it('lists each tool once in the touch drawer', async () => {
    const menu = renderMenu();
    menu.open();

    await screen.findByRole('dialog');
    expect(rowLabels()).toEqual(MENU_ROWS);
  });

  it('runs the tool whose row was tapped', async () => {
    const menu = renderMenu();
    menu.open();

    fireEvent.click(
      await screen.findByRole('button', { name: 'Set channel picture' })
    );

    expect(mocks.setPicture).toHaveBeenCalledOnce();
    expect(mocks.rename).not.toHaveBeenCalled();
  });

  it('lists each tool once in the desktop menu', async () => {
    mocks.touch = false;
    const menu = renderMenu();
    menu.open();

    const items = await screen.findAllByRole('menuitem');
    expect(items.map((item) => item.textContent?.trim())).toEqual(MENU_ROWS);
  });

  it('keeps desktop entity ordering without applying phone sections', async () => {
    mocks.touch = false;
    const mobileActionGroups = vi.fn((groups: SplitFileMenuActionGroups) => ({
      ...groups,
      entitySections: [groups.entity],
    }));
    const menu = renderMenu(undefined, {
      ops: [
        { id: 'pr-ask-macro', label: 'Ask Macro', icon: Icon },
        { id: 'pr-lifecycle-close', label: 'Close PR', icon: Icon },
      ],
      mobileActionGroups,
    });
    expect(mobileActionGroups).not.toHaveBeenCalled();
    const registered = mocks.titleActions.mock
      .lastCall?.[0] as SplitFileMenuActionGroups;
    expect(registered.entitySections).toBeUndefined();
    expect(registered.entity.map((action) => action.id)).toEqual([
      'pr-ask-macro',
      'pr-lifecycle-close',
    ]);
    menu.open();
    const items = await screen.findAllByRole('menuitem');
    expect(items.map((item) => item.textContent?.trim())).toEqual([
      'Ask Macro',
      'Close PR',
      ...MENU_ROWS,
    ]);
  });
});

describe('SplitFileMenu notification actions', () => {
  const channel = {
    type: 'channel',
    id: 'channel',
    name: 'General',
  } as unknown as EntityData;
  const sectionIds = () => {
    const groups = mocks.titleActions.mock.lastCall?.[0] as
      | Record<string, { id?: string }[]>
      | undefined;
    return {
      macro: groups?.macro.map(({ id }) => id),
      notifications: groups?.notifications.map(({ id }) => id),
    };
  };

  it('opens isolated touch sections through the registered title-menu callback', async () => {
    const ask = vi.fn();
    const lifecycle = vi.fn();
    const mobileActionGroups = (groups: SplitFileMenuActionGroups) => {
      const state = groups.entity.filter(
        (action) => action.id === 'pr-lifecycle-close'
      );
      const askMacro = groups.entity.filter(
        (action) => action.id === 'pr-ask-macro'
      );
      const other = groups.entity.filter(
        (action) =>
          action.id !== 'pr-lifecycle-close' && action.id !== 'pr-ask-macro'
      );
      return {
        ...groups,
        entity: [...state, ...askMacro, ...other],
        entitySections: [state, askMacro, other],
      };
    };
    const menu = renderMenu(undefined, {
      ops: [
        { id: 'pr-ask-macro', label: 'Ask Macro', icon: Icon, action: ask },
        {
          id: 'pr-lifecycle-close',
          label: 'Close PR',
          icon: Icon,
          action: lifecycle,
        },
        { id: 'other', label: 'Other entity', icon: Icon, action: vi.fn() },
      ],
      mobileActionGroups,
    });
    const registered = mocks.titleActions.mock
      .lastCall?.[0] as SplitFileMenuActionGroups;
    expect(
      registered.entitySections?.map((section) =>
        section.map((action) => action.id)
      )
    ).toEqual([['pr-lifecycle-close'], ['pr-ask-macro'], ['other']]);

    menu.open();
    const dialog = await screen.findByRole('dialog');
    const section = (label: string) =>
      within(dialog)
        .getByRole('button', { name: label })
        .closest('.rounded-3xl');
    expect(section('Close PR')).toBeTruthy();
    expect(section('Close PR')).not.toBe(section('Ask Macro'));
    expect(section('Ask Macro')).not.toBe(section('Rename'));
    expect(
      within(dialog)
        .getAllByRole('button')
        .map((button) => button.textContent?.trim())
    ).toEqual(['Close PR', 'Ask Macro', 'Other entity', ...MENU_ROWS]);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Close PR' }));
    expect(lifecycle).toHaveBeenCalledOnce();
    expect(ask).not.toHaveBeenCalled();

    menu.open();
    fireEvent.click(
      within(await screen.findByRole('dialog')).getByRole('button', {
        name: 'Ask Macro',
      })
    );
    expect(ask).toHaveBeenCalledOnce();
  });

  it('puts Mute and Notification Settings in a section of their own', () => {
    mocks.canMute = true;
    mocks.settingsMenu.mockReturnValue({});
    renderMenu(channel);

    expect(sectionIds()).toEqual({
      macro: [],
      notifications: ['mute', 'notification-settings'],
    });
  });

  it('keeps Mute with the platform actions without Notification Settings', () => {
    mocks.canMute = true;
    renderMenu(channel);

    expect(sectionIds()).toEqual({ macro: ['mute'], notifications: [] });
  });
});
