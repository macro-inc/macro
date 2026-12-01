import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import {
  useCallRecordingSettingsQuery,
  useSetCallRecordingSettingsMutation,
} from '@queries/call/recording-settings';
import type { CallRecordingSettings } from '@service-call/client';
import { SettingsPage } from '../settings/primitives';
import { RecordingSettings } from './components/recording-settings';

/** Settings › Calls, behind `enable-call-recording-settings`. */
export function CallSettings() {
  const userId = useUserId();
  const settings = useCallRecordingSettingsQuery(userId);
  const save = useSetCallRecordingSettingsMutation();

  const change = (next: CallRecordingSettings) => {
    const user = userId();
    if (!user) return;
    save.mutate(
      { userId: user, settings: next },
      { onError: () => toast.failure(t('calls.settingsSaveFailed')) }
    );
  };

  return (
    <SettingsPage
      title={t('settingsNav.tabCalls')}
      description={t('calls.settingsDescription')}
    >
      <RecordingSettings
        settings={settings.isPending ? undefined : settings.data}
        pending={settings.isPending}
        error={settings.isError && settings.data === undefined}
        onRetry={() => fireAndForget(settings.refetch(), 'call-settings')}
        onChange={change}
      />
    </SettingsPage>
  );
}
