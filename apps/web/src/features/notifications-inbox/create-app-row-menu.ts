import {
  copyNotificationLink,
  hasNotificationLink,
} from '@app/features/entity/extractors-notification/notification-copy-link';
import {
  makeMuteAction,
  notificationSettingsMenuFor,
} from '@app/features/next-soup/actions';
import type { SoupEntityActionItem } from '@app/features/soup/createSoupEntityActions';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { canOpenInNewTab } from '@components/app/tab-layout/open-in-new-tab';
import { toast } from '@core/component/Toast/Toast';
import { itemToBlockName } from '@core/constant/allBlocks';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import BellSlashIcon from '@icon/system/regular/bell-slash.svg';
import { createAgentSessionNotificationSettings } from '@notifications/primitives/create-agent-session-notification-settings';
import { useChannelNotificationSettings } from '@notifications/primitives/create-channel-notification-settings';
import { markEmailThreadSeen } from '@queries/email/read-state';
import type { DialogHandle } from '@ui';
import { ResultAsync } from 'neverthrow';
import type { Accessor } from 'solid-js';
import type { InboxRowMenu } from './context/notifications-inbox-context';

async function restoreOnceDismissed(
  dialog: DialogHandle | undefined,
  restore: () => void
) {
  if (!dialog) return;
  const { reason } = await dialog.closed;
  if (reason === 'dismissed') restore();
}

/**
 * A Notifications row menu's app side, under the open menu's owner: splits
 * and tabs as Home's row menu checks them, notification links, and the item's
 * Mute and Notification settings built as Home builds them.
 */
export function createAppRowMenu(entity: Accessor<EntityData>): InboxRowMenu {
  const notificationSource = useGlobalNotificationSource();
  const channelSettings = useChannelNotificationSettings();
  const agentSessionSettings = createAgentSessionNotificationSettings({
    active: () => entity().type === 'agent_session',
  });
  const muteAction = makeMuteAction({
    notificationSource: () => notificationSource,
    channelSettings,
  });

  const notificationItems = (restoreFocus: () => void) => {
    const entities = [entity()];
    const items: SoupEntityActionItem[] = [];
    if (muteAction.canExecute(entity())) {
      const muted = muteAction.isMuted(entity());
      const muteMenu = muteAction.menu(entities);
      items.push({
        id: 'mute',
        icon: muted ? BellIcon : BellSlashIcon,
        label: muted ? muteMenu.unmuteLabel : muteMenu.label,
        onClick: () => muteAction.execute(entities),
        muteMenu: {
          ...muteMenu,
          onSnooze: (until) =>
            fireAndForget(
              restoreOnceDismissed(
                muteAction.snooze(entities, until),
                restoreFocus
              ),
              'notifications-inbox'
            ),
        },
      });
    }
    const notificationSettingsMenu = notificationSettingsMenuFor(
      channelSettings,
      entities,
      agentSessionSettings
    );
    if (notificationSettingsMenu) {
      items.push({
        id: 'notification-settings',
        icon: BellIcon,
        label: t('channelSections.notificationSettings'),
        onClick: () => {},
        notificationSettingsMenu,
      });
    }
    return items;
  };

  return {
    canAppendSplit: () => globalSplitManager()?.canAppendSplit() ?? false,
    isOpenInSplit: () => {
      const item = entity();
      const contentId =
        item.type === 'channel_message' || item.type === 'channel_thread'
          ? item.channelId
          : item.id;
      return (
        globalSplitManager()?.getSplitByContent(
          itemToBlockName(item),
          contentId
        ) !== undefined
      );
    },
    canOpenInNewTab,
    hasLink: (notification) => hasNotificationLink(notification, entity()),
    copyLink: (notification) => copyNotificationLink(notification, entity()),
    markEmailRead: async (threadId) => {
      const marked = await ResultAsync.fromPromise(
        markEmailThreadSeen({ threadId, unread: true }),
        (error) => error
      );
      if (marked.isErr()) toast.failure(t('entityActions.toastMarkReadFailed'));
    },
    notificationItems,
  };
}
