import { t } from '@app/lib/i18n';
import { Button, ToggleSwitch } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { Match, Switch } from 'solid-js';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '../../../settings/primitives';
import type { useCalendarTimeZone } from '../../calendar-time-zone';
import { TimeZonePickerButton } from '../../components/time-zone-picker-sheet';
import { deviceTimeZone } from '../../core/time-zone';

/** Settings › Calendar's time zone section on touch, picking from a sheet. */
export function MobileTimeZoneSettings(props: {
  timeZone: ReturnType<typeof useCalendarTimeZone>;
}) {
  return (
    <SettingsSection title={t('calendar.timeZone')}>
      <SettingsCard>
        <SettingsRow
          label={t('calendar.yourTimeZone')}
          target="Your time zone"
          description={
            props.timeZone.error
              ? t('calendar.timeZoneLoadFailed')
              : t('calendar.timeZoneUsedFor')
          }
        >
          <Switch>
            <Match when={props.timeZone.error}>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => props.timeZone.retry()}
              >
                {t('calendar.retry')}
              </Button>
            </Match>
            <Match when={props.timeZone.settings()}>
              {(settings) => (
                <TimeZonePickerButton
                  value={
                    settings().timeZone?.timeZone ?? deviceTimeZone() ?? 'UTC'
                  }
                  onPick={props.timeZone.setTimeZone}
                />
              )}
            </Match>
            <Match when={props.timeZone.pending}>
              <Skeleton.Root label="Loading time zone" class="inline-flex">
                <Skeleton.Box radius="full" class="h-8 w-32" />
              </Skeleton.Root>
            </Match>
          </Switch>
        </SettingsRow>
        <SettingsRow
          label={t('calendar.askWhenDeviceTimeZoneDiffers')}
          target="Ask when this device is in another time zone"
        >
          <ToggleSwitch
            size="md"
            label={t('calendar.askWhenDeviceTimeZoneDiffers')}
            labelClass="sr-only"
            checked={props.timeZone.settings()?.askToUpdate ?? true}
            disabled={props.timeZone.settings() === undefined}
            onChange={props.timeZone.setAskToUpdate}
          />
        </SettingsRow>
      </SettingsCard>
    </SettingsSection>
  );
}
