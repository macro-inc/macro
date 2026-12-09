import type {
  SoupEntityActionGroup,
  SoupEntityActionItem,
} from '@app/features/soup/createSoupEntityActions';
import { t } from '@app/lib/i18n';
import { TOKENS } from '@core/hotkey/tokens';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowSquareOutIcon from '@icon/system/regular/arrow-square-out.svg';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import SplitIcon from '@icon/system/regular/columns.svg';
import EnvelopeOpenIcon from '@icon/system/regular/envelope-open.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import type { UnifiedNotification } from '@notifications/types';
import type {
  InboxRowMenu,
  NotificationInboxRow,
} from '../context/notifications-inbox-context';

/** What a menu is for: a row, or one notification unfolded from its stack. */
export type InboxMenuTarget = {
  row: NotificationInboxRow;
  notification?: UnifiedNotification;
};

/** What the list does for a menu's choices, each on the card it is for. */
export type InboxMenuActions = {
  markDone: (target: InboxMenuTarget) => void;
  /** Clear the row's unread dot, as opening it does. */
  markRead: (row: NotificationInboxRow) => void;
  open: (
    target: InboxMenuTarget,
    options: { newSplit: boolean; newTab?: boolean }
  ) => void;
  /** Give the list the keyboard back after a dialog a choice opened. */
  restoreFocus: () => void;
};

/**
 * A card's menu, with Home's row menu's labels, icons and shortcuts for the
 * same choices: Mark Done, Mark Read while the row is unread, and where the
 * list opens items beside it, Open in new split and Open in new tab; then
 * Copy Link; then the item's Mute and Notification settings. One
 * notification of a stack marks only itself done and copies its own link;
 * Mark Read reads its row, whose dot it shares. An email row's Mark Read
 * marks its mail read too, as Mail's does.
 */
export function inboxMenuGroups(
  target: InboxMenuTarget,
  actions: InboxMenuActions,
  app: InboxRowMenu,
  options: { beside: boolean }
): SoupEntityActionGroup[] {
  const { row, notification } = target;
  const top: SoupEntityActionItem[] = [
    {
      id: 'mark-done',
      icon: CheckCircleIcon,
      label: t('entityActions.markDone'),
      hotkeyToken: TOKENS.entity.action.markDone,
      onClick: () => actions.markDone(target),
    },
  ];
  if (row.unseen) {
    top.push({
      id: 'mark-read',
      icon: EnvelopeOpenIcon,
      label: t('entityActions.markRead'),
      onClick: () => {
        actions.markRead(row);
        if (row.type === 'email') {
          fireAndForget(
            app.markEmailRead(row.content.entity.id),
            'notifications-inbox'
          );
        }
      },
    });
  }
  if (options.beside && !app.isOpenInSplit()) {
    top.push({
      id: 'open-in-split',
      icon: SplitIcon,
      label: t('entityActions.openInNewSplit'),
      shortcut: 'shift+enter',
      // Without room for another split, the open would replace one.
      disabled: !app.canAppendSplit(),
      onClick: () => actions.open(target, { newSplit: true }),
    });
  }
  if (options.beside && app.canOpenInNewTab()) {
    top.push({
      id: 'open-in-tab',
      icon: ArrowSquareOutIcon,
      label: t('entityActions.openInNewTab'),
      onClick: () => actions.open(target, { newSplit: false, newTab: true }),
    });
  }

  const linked = notification ?? row.content.notifications[0];
  const copy: SoupEntityActionItem[] =
    linked && app.hasLink(linked)
      ? [
          {
            id: 'copy-link',
            icon: LinkIcon,
            copy: true,
            label: t('entityActions.copyLink'),
            onClick: () => app.copyLink(linked),
          },
        ]
      : [];

  return [
    { id: 'top', items: top },
    { id: 'copy', items: copy },
    {
      id: 'notifications',
      items: app.notificationItems(actions.restoreFocus),
    },
  ].filter((group) => group.items.length > 0);
}
