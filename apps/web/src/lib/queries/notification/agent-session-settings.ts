import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { notificationServiceClient } from '@service-notification/client';
import type { AgentSessionNotificationKind } from '@service-notification/generated/schemas/agentSessionNotificationKind';
import type { AgentSessionNotificationSettingsResponse } from '@service-notification/generated/schemas/agentSessionNotificationSettingsResponse';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { notificationKeys } from './keys';

/** Every kind, in the server's order; a session without a row has them all. */
export const ALL_AGENT_SESSION_NOTIFICATION_KINDS = [
  'agent_session_settled',
  'agent_session_waiting_for_input',
  'ping',
] as const satisfies readonly AgentSessionNotificationKind[];

// A paused mutation lives only in memory and replays on reconnect, so an
// offline change must fail and roll back instead of waiting.
const SETTINGS_NETWORK_MODE = 'always';
const MUTATION_KEY = ['notification', 'agent-session-settings'] as const;

async function fetchAgentSessionSettings() {
  const response = await throwOnErr(() =>
    notificationServiceClient.listAgentSessionNotificationSettings()
  );
  return response.sessions;
}

function agentSessionSettingsQueryOptions(enabled: boolean) {
  return queryOptions({
    queryKey: notificationKeys.agentSessionSettings.queryKey,
    queryFn: fetchAgentSessionSettings,
    enabled,
    staleTime: 1000 * 60 * 5,
    refetchOnWindowFocus: 'always',
    reconcile: 'sessionId',
  });
}

/** The viewer's agent sessions with any notification kind turned off. */
export function useAgentSessionNotificationSettingsQuery(
  enabled: Accessor<boolean>
) {
  return useQuery(() => agentSessionSettingsQueryOptions(enabled()));
}

function isEverything(enabled: readonly AgentSessionNotificationKind[]) {
  return ALL_AGENT_SESSION_NOTIFICATION_KINDS.every((kind) =>
    enabled.includes(kind)
  );
}

/** Store a session's settings as the server lists them: only with something off. */
function writeSessionSettings(
  sessionId: string,
  settings: AgentSessionNotificationSettingsResponse | undefined
) {
  queryClient.setQueryData<AgentSessionNotificationSettingsResponse[]>(
    notificationKeys.agentSessionSettings.queryKey,
    (previous) => {
      if (previous === undefined) return previous;
      const others = previous.filter((entry) => entry.sessionId !== sessionId);
      return settings && !isEverything(settings.enabled)
        ? [...others, settings]
        : others;
    }
  );
}

function cachedSessionSettings(sessionId: string) {
  return queryClient
    .getQueryData<AgentSessionNotificationSettingsResponse[]>(
      notificationKeys.agentSessionSettings.queryKey
    )
    ?.find((entry) => entry.sessionId === sessionId);
}

type AgentSessionSettingsVariables = {
  sessionId: string;
  enabled: AgentSessionNotificationKind[];
};

async function saveAgentSessionSettings({
  sessionId,
  enabled,
}: AgentSessionSettingsVariables) {
  return throwOnErr(() =>
    notificationServiceClient.updateAgentSessionNotificationSettings(
      sessionId,
      { enabled }
    )
  );
}

/** Replace one session's enabled kinds, optimistically. */
export function useAgentSessionNotificationSettingsMutation() {
  return useMutation(() => ({
    mutationKey: MUTATION_KEY,
    networkMode: SETTINGS_NETWORK_MODE,
    mutationFn: saveAgentSessionSettings,
    onMutate: async ({ sessionId, enabled }: AgentSessionSettingsVariables) => {
      await queryClient.cancelQueries({
        queryKey: notificationKeys.agentSessionSettings.queryKey,
      });
      const previous = cachedSessionSettings(sessionId);
      writeSessionSettings(sessionId, { sessionId, enabled });
      return { previous };
    },
    onError: (_error, { sessionId }, context) => {
      writeSessionSettings(sessionId, context?.previous);
    },
    onSuccess: (settings, { sessionId }) => {
      writeSessionSettings(sessionId, settings);
    },
    onSettled: () => {
      if (queryClient.isMutating({ mutationKey: MUTATION_KEY }) > 1) return;
      fireAndForget(
        queryClient.invalidateQueries({
          queryKey: notificationKeys.agentSessionSettings.queryKey,
        }),
        'notification-settings'
      );
    },
  }));
}
