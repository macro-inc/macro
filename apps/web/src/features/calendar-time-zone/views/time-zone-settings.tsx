import { TimezoneSelect } from '@app/components/timezone-select/TimezoneSelect';
import { timezoneOptions } from '@app/components/timezone-select/timezone-options';
import { formatLocale } from '@app/lib/i18n';
import { ToggleSwitch } from '@ui';
import { createMemo, Show } from 'solid-js';
import {
  SettingsCard,
  SettingsRow,
  SettingsSection,
} from '../../settings/primitives';
import type { useCalendarTimeZone } from '../calendar-time-zone';
import { deviceTimeZone } from '../core/time-zone';

/** Settings › Calendar's time zone section with a pointer. */
export function DesktopTimeZoneSettings(props: {
  timeZone: ReturnType<typeof useCalendarTimeZone>;
}) {
  const options = createMemo(() => timezoneOptions(undefined, formatLocale()));
  const zone = () => props.timeZone.timeZone() ?? deviceTimeZone() ?? 'UTC';
  return (
    <SettingsSection title="Time zone">
      <SettingsCard>
        <SettingsRow
          label="Your time zone"
          description={
            props.timeZone.error
              ? 'Could not load your time zone.'
              : 'Agents, routines and new events use it.'
          }
        >
          <Show
            when={!props.timeZone.error}
            fallback={
              <button
                type="button"
                class="text-xs underline"
                onClick={() => props.timeZone.retry()}
              >
                Retry
              </button>
            }
          >
            <TimezoneSelect
              value={zone()}
              onChange={props.timeZone.setTimeZone}
              options={options()}
              label="Your time zone"
              disabled={props.timeZone.pending}
              class="w-64"
            />
          </Show>
        </SettingsRow>
        <SettingsRow label="Ask when this device is in another time zone">
          <ToggleSwitch
            size="md"
            label="Ask when this device is in another time zone"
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
