import type { SoupEntityActionGroup } from '@app/features/soup/createSoupEntityActions';
import {
  SoupEntityActionDrawer,
  type SoupEntityDrawerAction,
  type SoupEntityDrawerActionGroup,
} from '@app/features/soup/SoupEntityActionDrawer';
import { SoupEntityActionMenuItems } from '@app/features/soup/SoupEntityActionsMenu';
import { clearRowPress } from '@components/app/mobile/rowPress';
import {
  ContextMenuContent,
  ContextMenuTrigger,
  dismissContextMenu,
} from '@core/component/ContextMenu';
import { touchHandler } from '@core/directive/touchHandler';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { deepEqual } from '@core/util/compareUtils';
import { ContextMenu } from '@kobalte/core/context-menu';
import {
  type Accessor,
  children,
  createMemo,
  createRenderEffect,
  createSignal,
  on,
  type ParentProps,
  Show,
} from 'solid-js';
import { useNotificationsInboxContext } from '../context/notifications-inbox-context';
import {
  type InboxMenuActions,
  type InboxMenuTarget,
  inboxMenuGroups,
} from '../primitives/row-menu';

type NotificationRowMenuProps = {
  target: InboxMenuTarget;
  actions: InboxMenuActions;
  /** The right-click menu opened on this card. */
  onOpen: () => void;
  /** The menu closed without handing the keyboard elsewhere. */
  onClose: () => void;
};

/**
 * The card's choices, built while its menu is open: the app's side of them
 * (its notification settings, its splits) is read under the menu's owner.
 */
function createMenuGroups(
  props: Pick<NotificationRowMenuProps, 'target' | 'actions'>
) {
  const context = useNotificationsInboxContext();
  const app = context.createRowMenu(() => props.target.row.content.entity);
  return createMemo(() =>
    inboxMenuGroups(props.target, props.actions, app, {
      // Touch opens items in place, never beside the list.
      beside: !isTouchDevice(),
    })
  );
}

function NotificationRowMenuItems(
  props: Pick<NotificationRowMenuProps, 'target' | 'actions'> & {
    open: () => boolean;
  }
) {
  const groups = createMenuGroups(props);
  return (
    <SoupEntityActionMenuItems
      groups={groups()}
      onActionComplete={() => {
        if (props.open()) dismissContextMenu();
      }}
    />
  );
}

/**
 * The drawer's choices, each kept as the same object while the card updates
 * under the open drawer, so its buttons stay mounted: an action reads the
 * card's current choice with its id when it renders or is pressed.
 */
function createDrawerGroups(
  groups: Accessor<SoupEntityActionGroup[]>
): Accessor<SoupEntityDrawerActionGroup[]> {
  const layout = createMemo(
    () => groups().map((group) => group.items.map((item) => item.id)),
    undefined,
    { equals: deepEqual }
  );
  const current = (id: string) =>
    groups()
      .flatMap((group) => group.items)
      .find((item) => item.id === id);
  const action = (id: string): SoupEntityDrawerAction => ({
    id,
    get label() {
      return current(id)?.label ?? '';
    },
    get icon() {
      return current(id)?.icon;
    },
    get disabled() {
      return current(id)?.disabled;
    },
    get destructive() {
      return current(id)?.destructive;
    },
    get copy() {
      return current(id)?.copy;
    },
    get muteMenu() {
      return current(id)?.muteMenu;
    },
    get notificationSettingsMenu() {
      return current(id)?.notificationSettingsMenu;
    },
    onClick: () => current(id)?.onClick(),
  });
  return createMemo(() => layout().map((ids) => ({ items: ids.map(action) })));
}

function NotificationRowDrawer(
  props: Pick<NotificationRowMenuProps, 'target' | 'actions'> & {
    onClose: () => void;
  }
) {
  const groups = createDrawerGroups(createMenuGroups(props));
  return (
    <SoupEntityActionDrawer
      entity={props.target.row.content.entity}
      groups={groups()}
      open
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    />
  );
}

/**
 * A card's actions: a right-click menu on desktop and tablets and, as on
 * Home and the routine list, a long-press drawer on a phone, where a tap
 * still opens the card and a swipe still marks it done.
 */
export function NotificationRowMenu(
  props: ParentProps<NotificationRowMenuProps>
) {
  const card = children(() => props.children);
  const [menuOpen, setMenuOpen] = createSignal(false);
  const [drawerOpen, setDrawerOpen] = createSignal(false);
  let trigger: HTMLElement | undefined;
  const openDrawer = () => {
    if (isMobile()) setDrawerOpen(true);
  };
  return (
    <>
      <ContextMenu
        onOpenChange={(open) => {
          // A tablet's long press opens this menu; it, and the menu
          // closing, end the card's press.
          if (trigger) clearRowPress(trigger);
          setMenuOpen(open);
          if (open) props.onOpen();
        }}
      >
        <ContextMenuTrigger
          as="div"
          disabled={isMobile()}
          ref={(element: HTMLElement) => {
            trigger = element;
            // A phone turned past the phone width becomes a tablet, whose
            // context menu has its own long press.
            createRenderEffect(
              on(isMobile, (mobile) => {
                if (mobile)
                  touchHandler(element, () => ({ onLongPress: openDrawer }));
              })
            );
          }}
          onContextMenu={(event: MouseEvent) => {
            // Android reports a long press as a context menu too.
            if (!isMobile()) return;
            event.preventDefault();
            openDrawer();
          }}
        >
          {card()}
        </ContextMenuTrigger>
        <ContextMenu.Portal>
          <ContextMenuContent
            class="min-w-64 max-w-[min(22rem,calc(100vw-1rem))] text-xs text-ink-muted"
            onCloseAutoFocus={(event) => {
              // The card isn't focusable: the list it is in takes the
              // keyboard back, unless a choice gave it to something else.
              event.preventDefault();
              props.onClose();
            }}
          >
            <NotificationRowMenuItems
              target={props.target}
              actions={props.actions}
              open={menuOpen}
            />
          </ContextMenuContent>
        </ContextMenu.Portal>
      </ContextMenu>
      <Show when={drawerOpen()}>
        <NotificationRowDrawer
          target={props.target}
          actions={props.actions}
          onClose={() => setDrawerOpen(false)}
        />
      </Show>
    </>
  );
}
