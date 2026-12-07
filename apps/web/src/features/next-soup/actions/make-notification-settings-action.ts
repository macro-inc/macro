import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import type {
  AgentSessionSettingsMenuProps,
  ChannelSettingsMenuProps,
  NotificationSettingsMenuProps,
} from '@notifications/components/NotificationSettingsMenu';
import { presetSummary } from '@notifications/components/notification-settings-labels';
import type { AgentSessionNotificationSettingsState } from '@notifications/primitives/create-agent-session-notification-settings';
import type { ChannelNotificationSettingsState } from '@notifications/primitives/create-channel-notification-settings';

/** What a channel's Notification Settings read and write. */
export type ChannelMenuSettings = Pick<
  ChannelNotificationSettingsState,
  | 'enabled'
  | 'channel'
  | 'pending'
  | 'setChannelPreset'
  | 'setChannelKinds'
  | 'followSectionSettings'
>;

/**
 * Notification Settings for one channel or one agent session, or nothing
 * for any other selection.
 */
export function notificationSettingsMenuFor(
  settings: ChannelMenuSettings,
  entities: EntityData[],
  agentSessionSettings?: AgentSessionNotificationSettingsState
): NotificationSettingsMenuProps | undefined {
  const [entity] = entities;
  if (entities.length === 1 && entity?.type === 'agent_session') {
    return agentSessionSettings
      ? agentSessionMenu(agentSessionSettings, entity.id, entity.name)
      : undefined;
  }
  return channelMenu(settings, entities);
}

/**
 * One agent session's settings: Everything, Only when it needs me (no turn
 * ends), Custom or Nothing, for the viewer alone.
 */
function agentSessionMenu(
  settings: AgentSessionNotificationSettingsState,
  sessionId: string,
  name: string
): AgentSessionSettingsMenuProps | undefined {
  if (!settings.enabled()) return undefined;
  const view = settings.session(sessionId);
  const run = (write: Promise<unknown>) =>
    fireAndForget(write, 'entity-actions');
  return {
    subject: 'agent_session',
    preset: view.preset,
    enabled: view.enabled,
    targetName: name || t('agentNotificationSettings.unnamedSession'),
    // Until the stored settings load, the view is the all-on default; a
    // write from it could turn back on kinds the viewer turned off.
    disabled: !settings.loaded() || settings.pending(),
    onPreset: (preset) => run(settings.setSessionPreset(sessionId, preset)),
    onSetKinds: (kinds) => run(settings.setSessionKinds(sessionId, kinds)),
  };
}

/**
 * Notification Settings for one channel: All messages, Messages involving
 * me, Custom or Nothing. Choosing one gives the channel its own setting for
 * every kind; Use section default hands them all back to its sections.
 */
function channelMenu(
  settings: ChannelMenuSettings,
  entities: EntityData[]
): ChannelSettingsMenuProps | undefined {
  const [entity] = entities;
  if (
    !settings.enabled() ||
    entities.length !== 1 ||
    entity?.type !== 'channel'
  ) {
    return undefined;
  }

  const view = settings.channel(entity.id, entity.channelType);
  const run = (write: Promise<unknown>) =>
    fireAndForget(write, 'entity-actions');
  const inSections = view.sectionNames !== '';
  const inherited =
    inSections && !view.hasOwnSettings
      ? t('channelSections.inheritedFrom', { names: view.sectionNames })
      : undefined;
  return {
    preset: view.preset,
    enabled: view.enabled,
    hint: inherited,
    source: view.hasOwnSettings
      ? t('channelSections.settingsFromChannel')
      : inherited,
    targetName: entity.name || t('channelSections.unnamedChannel'),
    disabled: settings.pending(),
    onPreset: (preset) => run(settings.setChannelPreset(entity.id, preset)),
    onSetKinds: (kinds) => run(settings.setChannelKinds(entity.id, kinds)),
    sectionDefault:
      view.hasOwnSettings && inSections
        ? {
            description: t('channelSections.sectionDefaultDescription', {
              preset: presetSummary(view.inheritedPreset),
              names: view.sectionNames,
            }),
            onSelect: () => run(settings.followSectionSettings(entity.id)),
          }
        : undefined,
  };
}
