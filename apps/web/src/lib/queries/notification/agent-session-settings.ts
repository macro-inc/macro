import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { notificationServiceClient } from '@service-notification/client';
import type { AgentSessionNotificationKind } from '@service-notification/generated/schemas/agentSessionNotificationKind';
import type { AgentSessionNotificationSettingsResponse } from '@service-notification/generated/schemas/agentSessionNotificationSettingsResponse';
import {
  queryOptions,
  useIsMutating,
  useMutation,
  useQuery,
} from '@tanstack/solid-query';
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
// Writes run one at a time, in the order chosen, so a slow earlier write
// never lands after a later one.
const MUTATION_SCOPE = { id: 'notification-agent-session-settings' };

async function fetchAgentSessionSettings() {
  const response = await throwOnErr(() =>
    notificationServiceClient.listAgentSessionNotificationSettings()
  );
  // A read that lands while a write is on its way, from a focus or a newly
  // opened menu, can predate the write and would undo the choice on screen.
  // Keep the choice; the last write to settle reads the settings again.
  const cached = queryClient.getQueryData<
    AgentSessionNotificationSettingsResponse[]
  >(notificationKeys.agentSessionSettings.queryKey);
  if (cached !== undefined && writesPending()) return cached;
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

function writesPending() {
  return queryClient.isMutating({ mutationKey: MUTATION_KEY }) > 0;
}

function isWriteFor(variables: unknown, sessionId: string) {
  return (
    typeof variables === 'object' &&
    variables !== null &&
    'sessionId' in variables &&
    variables.sessionId === sessionId
  );
}

/**
 * Whether a later write for the session is still on its way. Its optimistic
 * value is newer than this write's answer, so this write leaves the cache be.
 */
function laterWriteFor(sessionId: string) {
  return (
    queryClient.isMutating({
      mutationKey: MUTATION_KEY,
      predicate: (mutation) => isWriteFor(mutation.state.variables, sessionId),
    }) > 1
  );
}

/**
 * Each session's settings as the server last confirmed them, kept while its
 * writes are on their way, so a failure restores what the server holds and
 * not another write's optimistic choice.
 */
const confirmedSettings = new Map<
  string,
  AgentSessionNotificationSettingsResponse | undefined
>();

/** How many settings writes are on their way, from any menu. */
export function useAgentSessionNotificationSettingsWrites() {
  return useIsMutating(() => ({ mutationKey: MUTATION_KEY }));
}

/** Replace one session's enabled kinds, optimistically. */
export function useAgentSessionNotificationSettingsMutation() {
  return useMutation(() => ({
    mutationKey: MUTATION_KEY,
    scope: MUTATION_SCOPE,
    networkMode: SETTINGS_NETWORK_MODE,
    mutationFn: saveAgentSessionSettings,
    onMutate: async ({ sessionId, enabled }: AgentSessionSettingsVariables) => {
      await queryClient.cancelQueries({
        queryKey: notificationKeys.agentSessionSettings.queryKey,
      });
      // The first of a run of writes records what the server holds; the
      // run's last write to settle clears it.
      if (!confirmedSettings.has(sessionId)) {
        confirmedSettings.set(sessionId, cachedSessionSettings(sessionId));
      }
      writeSessionSettings(sessionId, { sessionId, enabled });
    },
    onError: (_error, { sessionId }) => {
      if (laterWriteFor(sessionId)) return;
      writeSessionSettings(sessionId, confirmedSettings.get(sessionId));
      confirmedSettings.delete(sessionId);
    },
    onSuccess: (settings, { sessionId }) => {
      if (laterWriteFor(sessionId)) {
        confirmedSettings.set(sessionId, settings);
        return;
      }
      writeSessionSettings(sessionId, settings);
      confirmedSettings.delete(sessionId);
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
