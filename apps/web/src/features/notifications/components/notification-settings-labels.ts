import { t } from '@app/lib/i18n';
import { match } from 'ts-pattern';
import type { NotificationPreset } from '../core/channel-notification-settings';
import type {
  NotificationSettingKind,
  NotificationSettingsSubject,
} from '../core/notification-kinds';

export function presetLabel(
  preset: NotificationPreset,
  subject: NotificationSettingsSubject = 'channel'
) {
  return match(preset)
    .with('all', () =>
      match(subject)
        .with('channel', () => t('channelSections.notifyAll'))
        .with('agent_session', () =>
          t('agentNotificationSettings.notifyEverything')
        )
        .exhaustive()
    )
    .with('involving', () =>
      match(subject)
        .with('channel', () => t('channelSections.notifyInvolving'))
        .with('agent_session', () =>
          t('agentNotificationSettings.notifyWhenNeeded')
        )
        .exhaustive()
    )
    .with('custom', () => t('channelSections.notifyCustom'))
    .with('nothing', () => t('channelSections.notifyNothing'))
    .exhaustive();
}

/** The preset's name where it summarizes the current setting. */
export function presetSummary(
  preset: NotificationPreset,
  subject: NotificationSettingsSubject = 'channel'
) {
  return preset === 'custom'
    ? t('channelSections.notifyCustomShort')
    : presetLabel(preset, subject);
}

export function notificationKindLabel(kind: NotificationSettingKind) {
  return match(kind)
    .with('channel_message_send', () =>
      t('channelSections.kindTopLevelMessages')
    )
    .with('channel_message_reply', () => t('channelSections.kindThreadReplies'))
    .with('channel_mention', () => t('channelSections.kindMentions'))
    .with('channel_message_reaction', () => t('channelSections.kindReactions'))
    .with('call_started', () => t('channelSections.kindCalls'))
    .with('channel_access_requested', () =>
      t('channelSections.kindJoinRequests')
    )
    .with('agent_session_settled', () =>
      t('agentNotificationSettings.kindTurnEnded')
    )
    .with('agent_session_waiting_for_input', () =>
      t('agentNotificationSettings.kindWaitingForInput')
    )
    .with('ping', () => t('agentNotificationSettings.kindPings'))
    .exhaustive();
}
