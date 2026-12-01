import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { enableAgentSessionNotificationSettings } from '@core/constant/featureFlags';
import { catchToResult } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import {
  useAgentSessionNotificationSettingsMutation,
  useAgentSessionNotificationSettingsQuery,
} from '@queries/notification/agent-session-settings';
import type { AgentSessionNotificationKind } from '@service-notification/generated/schemas/agentSessionNotificationKind';
import { createMemo } from 'solid-js';
import {
  AGENT_SESSION_NOTIFICATION_KINDS,
  AGENT_SESSION_PRESET_KINDS,
  agentSessionPresetFor,
} from '../core/agent-session-notification-settings';
import type { NotificationPreset } from '../core/channel-notification-settings';

export type AgentSessionNotificationView = {
  enabled: ReadonlySet<AgentSessionNotificationKind>;
  preset: NotificationPreset;
};

const EVERYTHING: AgentSessionNotificationView = {
  enabled: new Set(AGENT_SESSION_NOTIFICATION_KINDS),
  preset: 'all',
};

/**
 * The viewer's notification settings for agent sessions, for menus, with
 * their writes. Each kind is on until turned off for a session.
 */
export function createAgentSessionNotificationSettings() {
  const flag = useFeatureFlag(enableAgentSessionNotificationSettings);
  const enabled = () => flag().enabled;
  const query = useAgentSessionNotificationSettingsQuery(enabled);
  const mutation = useAgentSessionNotificationSettingsMutation();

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
    pending: () => mutation.isPending,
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
