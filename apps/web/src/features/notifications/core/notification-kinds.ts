import type { AgentSessionNotificationKind } from '@service-notification/generated/schemas/agentSessionNotificationKind';
import type { ChannelNotificationKind } from '@service-notification/generated/schemas/channelNotificationKind';
import { match } from 'ts-pattern';
import { AGENT_SESSION_NOTIFICATION_KINDS } from './agent-session-notification-settings';
import { CHANNEL_NOTIFICATION_KINDS } from './channel-notification-settings';

/** What a Notification settings menu is for; each has its own kinds and preset names. */
export type NotificationSettingsSubject = 'channel' | 'agent_session';

export type NotificationSettingKind =
  | ChannelNotificationKind
  | AgentSessionNotificationKind;

/** The subject's kinds, in menu order. */
export function kindsFor(
  subject: NotificationSettingsSubject
): readonly NotificationSettingKind[] {
  return match(subject)
    .with('channel', () => CHANNEL_NOTIFICATION_KINDS)
    .with('agent_session', () => AGENT_SESSION_NOTIFICATION_KINDS)
    .exhaustive();
}

export function isChannelKind(
  kind: NotificationSettingKind
): kind is ChannelNotificationKind {
  return (CHANNEL_NOTIFICATION_KINDS as readonly string[]).includes(kind);
}

export function isAgentSessionKind(
  kind: NotificationSettingKind
): kind is AgentSessionNotificationKind {
  return (AGENT_SESSION_NOTIFICATION_KINDS as readonly string[]).includes(kind);
}
