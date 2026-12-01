import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { t } from '@app/lib/i18n';
import type { CallRecordingSettings } from '@service-call/client';
import { Button, ToggleSwitch } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '../../settings/primitives';

/**
 * Settings › Calls' recording section: whether calls the person starts or
 * organizes are recorded, and whether people who join are told. The notice
 * only matters while recording is on, so it is disabled otherwise.
 */
export function RecordingSettings(props: {
  settings: CallRecordingSettings | undefined;
  pending: boolean;
  error: boolean;
  onRetry: () => void;
  onChange: (settings: CallRecordingSettings) => void;
}) {
  const recording = () => props.settings?.recordingEnabled ?? false;
  return (
    <SettingsSection
      title={t('calls.settingsRecording')}
      target="Recording"
      description={t('calls.settingsRecordingDescription')}
    >
      <SettingsCard>
        <SettingsRow
          label={t('calls.settingsRecordCalls')}
          description={
            props.error
              ? t('calls.settingsLoadFailed')
              : t('calls.settingsRecordCallsDescription')
          }
        >
          <Switch>
            <Match when={props.error}>
              <Button variant="ghost" size="sm" onClick={() => props.onRetry()}>
                {t('common.retry')}
              </Button>
            </Match>
            <Match when={props.settings}>
              {(settings) => (
                <ToggleSwitch
                  size="md"
                  label={t('calls.settingsRecordCalls')}
                  labelClass="sr-only"
                  checked={settings().recordingEnabled}
                  onChange={(recordingEnabled) =>
                    props.onChange({ ...settings(), recordingEnabled })
                  }
                />
              )}
            </Match>
            <Match when={props.pending}>
              <ListSkeleton.Bar class="h-6 w-11 rounded-full" />
            </Match>
          </Switch>
        </SettingsRow>
        <Show when={props.settings}>
          {(settings) => (
            <SettingsRow
              label={t('calls.settingsParticipantNotice')}
              description={
                recording()
                  ? t('calls.settingsParticipantNoticeDescription')
                  : t('calls.settingsParticipantNoticeNeedsRecording')
              }
              muted={!recording()}
            >
              <ToggleSwitch
                size="md"
                label={t('calls.settingsParticipantNotice')}
                labelClass="sr-only"
                checked={recording() && settings().participantNotice}
                disabled={!recording()}
                onChange={(participantNotice) =>
                  props.onChange({ ...settings(), participantNotice })
                }
              />
            </SettingsRow>
          )}
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}
