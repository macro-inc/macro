import { throwOnErr } from '@core/util/result';
import {
  type CallRecordingSettings,
  callServiceClient,
} from '@service-call/client';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import {
  type CachedQuerySnapshot,
  isLastPendingSave,
  replaceCachedQuery,
} from '../calendar/setting-saves';
import { queryClient } from '../client';
import { CALL_RECORDING_SETTINGS_MUTATION_KEY, callKeys } from './keys';

function callRecordingSettingsQueryOptions(userId: string | undefined) {
  return queryOptions({
    queryKey: callKeys.recordingSettings(userId ?? '').queryKey,
    queryFn: ({ signal }) =>
      throwOnErr(() => callServiceClient.getRecordingSettings(signal)),
    enabled: Boolean(userId),
    staleTime: 60_000,
  });
}

/** Whether the calls this person owns are recorded, and whether joiners are told. */
export function useCallRecordingSettingsQuery(
  userId: Accessor<string | undefined>
) {
  return useQuery(() => callRecordingSettingsQueryOptions(userId()));
}

interface RecordingSettingsChange {
  userId: string;
  settings: CallRecordingSettings;
}

const setRecordingSettingsMutationOptions = {
  mutationKey: CALL_RECORDING_SETTINGS_MUTATION_KEY,
  scope: { id: 'call-recording-settings' },
  mutationFn: ({ settings }: RecordingSettingsChange) =>
    throwOnErr(() => callServiceClient.setRecordingSettings(settings)),
  onMutate: ({ userId, settings }: RecordingSettingsChange) =>
    replaceCachedQuery<CallRecordingSettings>(
      callKeys.recordingSettings(userId).queryKey,
      () => settings
    ),
  onSuccess: (
    settings: CallRecordingSettings,
    { userId }: RecordingSettingsChange
  ) => {
    if (isLastPendingSave(CALL_RECORDING_SETTINGS_MUTATION_KEY))
      queryClient.setQueryData(
        callKeys.recordingSettings(userId).queryKey,
        settings
      );
  },
  onError: (
    _error: unknown,
    { userId }: RecordingSettingsChange,
    snapshot: CachedQuerySnapshot<CallRecordingSettings> | undefined
  ) => {
    if (!isLastPendingSave(CALL_RECORDING_SETTINGS_MUTATION_KEY)) return;
    const queryKey = callKeys.recordingSettings(userId).queryKey;
    if (snapshot?.previous)
      queryClient.setQueryData(queryKey, snapshot.previous);
    // An earlier save that failed meanwhile left its choice in that snapshot.
    return queryClient.invalidateQueries({ queryKey });
  },
};

/** Save the person's recording settings; calls already running keep theirs. */
export function useSetCallRecordingSettingsMutation() {
  return useMutation(() => setRecordingSettingsMutationOptions);
}
