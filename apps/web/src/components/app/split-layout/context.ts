import type { HotkeyToken } from '@core/hotkey/tokens';
import type { NotificationMuteMenuProps } from '@notifications/components/NotificationMuteMenu';
import type { NotificationSettingsMenuProps } from '@notifications/components/NotificationSettingsMenu';
import type { NullableSize } from '@solid-primitives/resize-observer';
import {
  type Accessor,
  type Component,
  createContext,
  type JSX,
  type Setter,
  type Signal,
} from 'solid-js';
import type { PriorityCollapser } from '../../priority-collapse/createPriorityCollapser';
import type { SplitHandle, SplitManager } from './layoutManager';
import type { ReplaceOwnedSlot } from './utils/createOwnedSlots';

export const SplitLayoutContext = createContext<{
  manager: SplitManager;
}>();

export type SplitBottomPanelRegistration = {
  id: string;
  title?: JSX.Element;
  content: () => JSX.Element;
  onClose?: () => void;
};

export type SplitFileMenuAction = {
  /** Stable identity for a row while its metadata changes. */
  id?: string;
  label: string | JSX.Element;
  disabledReason?: string;
  icon?: Component;
  action?: (e?: MouseEvent) => void | Promise<unknown>;
  /** Destructive presentation chosen by the action owner. */
  danger?: boolean;
  /** Clipboard actions acknowledge completion inline without dismissing the menu. */
  copy?: boolean;
  children?: SplitFileMenuAction[];
  muteMenu?: NotificationMuteMenuProps;
  notificationSettingsMenu?: NotificationSettingsMenuProps;
  /** Desktop-only composed item, such as an entity picker submenu. */
  menuItem?: Component<{ onActionComplete?: () => void }>;
  /** Only set when the token's shortcut is executable from the split. */
  hotkeyToken?: HotkeyToken;
  group?: SplitFileMenuActionGroup;
};

/** Menu sections, in render order. */
export type SplitFileMenuActionGroups = {
  /** Actions specific to the block's entity type, e.g. email's Mark done. */
  entity: SplitFileMenuAction[];
  /** Optional consecutive entity-only sections for the touch action drawer. */
  entitySections?: SplitFileMenuAction[][];
  /** Email sender actions. */
  sender: SplitFileMenuAction[];
  /** Share, Copy Link, Copy ID, and friends. */
  sharing: SplitFileMenuAction[];
  /** Macro platform features: Favorite, Mute, Remind me, Add tag. */
  macro: SplitFileMenuAction[];
  /** Mute and Notification Settings, together when a channel has both. */
  notifications: SplitFileMenuAction[];
  /** Non-destructive operations on the file itself: Duplicate, Rename, Move, Download. */
  file: SplitFileMenuAction[];
  /** Destructive actions, always last. */
  delete: SplitFileMenuAction[];
};

/**
 * Menu section an action renders in. Untagged tools and ops default to the
 * entity section — a block's own actions are entity-specific unless said
 * otherwise; a `group` tag moves an action to another section (Share and
 * Download live with their injected siblings, email keeps sender actions
 * right below its entity actions).
 */
export type SplitFileMenuActionGroup = Exclude<
  keyof SplitFileMenuActionGroups,
  'entitySections'
>;

export type SplitFileMenuActionSection = {
  key: string;
  actions: SplitFileMenuAction[];
};

export function getSplitFileMenuActionSections(
  groups: SplitFileMenuActionGroups
): SplitFileMenuActionSection[] {
  const entitySections = groups.entitySections?.map((actions, index) => ({
    key: `entity-${index}`,
    actions,
  })) ?? [{ key: 'entity', actions: groups.entity }];
  const sections: SplitFileMenuActionSection[] = [
    ...entitySections,
    { key: 'sender', actions: groups.sender },
    { key: 'sharing', actions: groups.sharing },
    { key: 'macro', actions: groups.macro },
    { key: 'notifications', actions: groups.notifications },
    { key: 'file', actions: groups.file },
    { key: 'delete', actions: groups.delete },
  ];

  return sections.filter((section) => section.actions.length > 0);
}

export type SplitPanelContextType = {
  handle: SplitHandle;
  splitHotkeyScope: string;
  /**
   * The split's own scope. An inline preview gives its content a narrower
   * `splitHotkeyScope`, which a key pressed on the split itself never reaches.
   */
  splitRootHotkeyScope?: string;
  /** Whether mounted block content is rendered in a passive inline preview. */
  isInlinePreview?: boolean;
  isPanelActive: Accessor<boolean>;
  panelRef: Accessor<HTMLElement | null>;
  /** The element last pressed in the panel, kept in view when it opens a split. */
  pointerTarget?: () => Element | undefined;
  panelSize: NullableSize;
  contentOffsetTop: Accessor<number>;
  setContentOffsetTop: Setter<number>;
  /**
   * Whether workspace navigation is hidden in a split other than the first.
   * Owned by the split, so it carries across the views the split shows.
   */
  navigationCollapsed?: Signal<boolean>;
  bottomPanel: Accessor<SplitBottomPanelRegistration | undefined>;
  registerBottomPanel: (panel: SplitBottomPanelRegistration) => () => void;
  /**
   * The touch sheet's pinned chrome between its handle and scrolling content,
   * for actions that stay in reach; absent outside a touch popover.
   */
  drawerHeader?: Accessor<HTMLElement | undefined>;
  /**
   * Pinned actions below the touch sheet's scroll body; absent outside a touch popover.
   * Render SheetFooter here to own safe-area padding and the scroll-edge fade.
   */
  drawerFooter?: Accessor<HTMLElement | undefined>;
  /** The touch sheet's scroll viewport; absent outside a touch popover. */
  drawerScrollBody?: Accessor<HTMLElement | undefined>;
  /**
   * Opens the touch sheet at a fixed height (70% by default) while the calling
   * owner lives. The latest live owner wins; removing it restores the previous
   * request, or natural height when none remain. An opaque surface follows the
   * same owner lifetime. Absent outside a touch popover.
   */
  fillDrawer?: (
    requestedHeight?: number,
    options?: { opaque?: boolean }
  ) => void;
  layoutRefs: {
    headerLeft?: HTMLDivElement;
    headerRight?: HTMLDivElement;
    toolbarLeft?: HTMLDivElement;
    toolbarRight?: HTMLDivElement;
  };
  /**
   * Set while a mobile view's `MobileHeader` owns this pane's header. Other
   * header contributions stand down, so the header shows only what that view
   * composes.
   */
  mobileHeaderOwner: Signal<symbol | undefined>;
  /**
   * How many header contributions declared 32px controls (`SplitHeaderRight`
   * with `size="md"`), so the header's own controls match them.
   */
  headerMdControls?: Signal<number>;
  titleFileMenuRef: Accessor<HTMLDivElement | undefined>;
  setTitleFileMenuRef: Setter<HTMLDivElement | undefined>;
  titleFileMenuTrigger: Accessor<(() => void) | undefined>;
  setTitleFileMenuTrigger: Setter<(() => void) | undefined>;
  titleFileMenuActions: Accessor<SplitFileMenuActionGroups | undefined>;
  setTitleFileMenuActions: Setter<SplitFileMenuActionGroups | undefined>;
  replaceOwnedSlot: ReplaceOwnedSlot;
  headerCollapser: PriorityCollapser;
  toolbarCollapser: PriorityCollapser;
};

export const SplitPanelContext = createContext<SplitPanelContextType>();
