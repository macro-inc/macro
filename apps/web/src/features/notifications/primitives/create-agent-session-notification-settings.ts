import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableAgentSessionNotificationSettings } from '@core/constant/featureFlags';
import { useIsAuthenticated } from '@core/context/user';
import { catchToResult } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import {
  useAgentSessionNotificationSettingsMutation,
  useAgentSessionNotificationSettingsQuery,
  useAgentSessionNotificationSettingsWrites,
} from '@queries/notification/agent-session-settings';
import type { AgentSessionNotificationKind } from '@service-notification/generated/schemas/agentSessionNotificationKind';
import { type Accessor, createMemo } from 'solid-js';
import {
  AGENT_SESSION_NOTIFICATION_KINDS,
  AGENT_SESSION_PRESET_KINDS,
  agentSessionPresetFor,
  shouldLoadAgentSessionSettings,
} from '../core/agent-session-notification-settings';
import type { NotificationPreset } from '../core/channel-notification-settings';

export type AgentSessionNotificationView = {
  enabled: ReadonlySet<AgentSessionNotificationKind>;
  preset: NotificationPreset;
};

type AgentSessionNotificationSettingsOptions = {
  /**
   * Whether the caller may show a session's settings now, such as a menu
   * whose subject is an agent session. The settings load only while it is
   * true; without it they load whenever the feature is on.
   */
  active?: Accessor<boolean>;
};

const EVERYTHING: AgentSessionNotificationView = {
  enabled: new Set(AGENT_SESSION_NOTIFICATION_KINDS),
  preset: 'all',
};

/**
 * The viewer's notification settings for agent sessions, for menus, with
 * their writes. Each kind is on until turned off for a session.
 */
export function createAgentSessionNotificationSettings(
  options: AgentSessionNotificationSettingsOptions = {}
) {
  const flag = useFeatureFlag(enableAgentSessionNotificationSettings);
  const authenticated = useIsAuthenticated();
  const gate = (active: boolean) =>
    shouldLoadAgentSessionSettings({
      flagEnabled: flag().enabled,
      authenticated: authenticated(),
      active,
    });
  // Whether a menu offers the settings at all; they load only while active.
  const enabled = () => gate(true);
  const query = useAgentSessionNotificationSettingsQuery(() =>
    gate(options.active?.() ?? true)
  );
  const mutation = useAgentSessionNotificationSettingsMutation();
  const writes = useAgentSessionNotificationSettingsWrites();

  const sessions = createMemo(() => {
    const settings = new Map<string, AgentSessionNotificationView>();
    if (!queryReadyGate(query)) return settings;
    for (const entry of query.data ?? []) {
      const kinds = new Set(entry.enabled);
      settings.set(entry.sessionId, {
        enabled: kinds,
        preset: agentSessionPresetFor(kinds),
      });
    }
    return settings;
  });

  const session = (sessionId: string): AgentSessionNotificationView =>
    sessions().get(sessionId) ?? EVERYTHING;

  /** Choose exactly which kinds the session notifies the viewer about. */
  const setSessionKinds = (
    sessionId: string,
    kinds: ReadonlySet<AgentSessionNotificationKind>
  ) =>
    Telemetry.span(
      'notifications.settings.set_agent_session_kinds',
      async (span) => {
        span.setAttr('agent_session.id', sessionId);
        const result = await catchToResult(() =>
          mutation.mutateAsync({
            sessionId,
            enabled: AGENT_SESSION_NOTIFICATION_KINDS.filter((kind) =>
              kinds.has(kind)
            ),
          })
        );
        if (result.isErr()) {
          span.error(result.error);
          toast.failure(t('channelSections.notificationSettingsFailed'));
        }
        return result.isOk();
      }
    );

  return {
    enabled,
    /** Whether the stored settings have loaded; until then nothing is editable. */
    loaded: () => queryReadyGate(query),
    /** A write from any menu is on its way; another waits until it lands. */
    pending: () => writes() > 0,
    session,
    setSessionKinds,
    setSessionPreset: (
      sessionId: string,
      preset: Exclude<NotificationPreset, 'custom'>
    ) =>
      setSessionKinds(sessionId, new Set(AGENT_SESSION_PRESET_KINDS[preset])),
  };
}

export type AgentSessionNotificationSettingsState = ReturnType<
  typeof createAgentSessionNotificationSettings
>;
