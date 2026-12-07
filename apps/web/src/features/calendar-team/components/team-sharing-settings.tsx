import { t } from '@app/lib/i18n';
import { createMemo, Show } from 'solid-js';
import { SettingsSelect } from '../../settings/components/settings-select';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '../../settings/primitives';
import type { CalendarSharing } from '../core/model';

export function calendarSharingOptions(): {
  id: CalendarSharing;
  name: string;
  description: string;
}[] {
  return [
    {
      id: 'busy_only',
      name: t('calendar.sharingBusy'),
      description: t('calendar.sharingBusyDescription'),
    },
    {
      id: 'all',
      name: t('calendar.sharingDetails'),
      description: t('calendar.sharingDetailsDescription'),
    },
    {
      id: 'none',
      name: t('calendar.sharingNothing'),
      description: t('calendar.sharingNothingDescription'),
    },
  ];
}

export function TeamSharingSettings(props: {
  hasTeam: boolean;
  teamLoading: boolean;
  sharing: CalendarSharing | undefined;
  error: boolean;
  onChange: (sharing: CalendarSharing) => void;
  onRetry: () => void;
}) {
  const choices = createMemo(calendarSharingOptions);
  const choice = () => choices().find((option) => option.id === props.sharing);
  return (
    <SettingsSection
      title={t('calendar.teamSharing')}
      target="Team sharing"
      description={t('calendar.teamSharingDescription')}
    >
      <SettingsCard>
        <Show
          when={props.hasTeam}
          fallback={
            <SettingsRow
              label={
                props.teamLoading
                  ? t('calendar.loadingTeamSharing')
                  : props.error
                    ? t('calendar.teamSharingUnavailable')
                    : t('calendar.joinTeamToShare')
              }
            >
              <Show when={props.error}>
                <button
                  type="button"
                  class="text-xs underline"
                  onClick={props.onRetry}
                >
                  {t('calendar.retry')}
                </button>
              </Show>
            </SettingsRow>
          }
        >
          <SettingsRow
            label={t('calendar.shareWithTeammates')}
            description={
              props.error
                ? t('calendar.sharingLoadFailed')
                : choice()?.description
            }
            stackOnNarrow
          >
            <Show
              when={!props.error}
              fallback={
                <button
                  type="button"
                  class="text-xs underline"
                  onClick={props.onRetry}
                >
                  {t('calendar.retry')}
                </button>
              }
            >
              <SettingsSelect
                label={t('calendar.shareWithTeammates')}
                class="w-full @[460px]:w-auto @[460px]:min-w-56 @[460px]:max-w-[22rem]"
                options={choices()}
                value={props.sharing}
                placeholder={t('common.loading')}
                disabled={props.sharing === undefined}
                onChange={(id) => {
                  const next = choices().find((option) => option.id === id);
                  if (next) props.onChange(next.id);
                }}
              />
            </Show>
          </SettingsRow>
        </Show>
      </SettingsCard>
    </SettingsSection>
  );
}
