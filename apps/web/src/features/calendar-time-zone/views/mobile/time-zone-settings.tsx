import { ToggleSwitch } from '@ui';
import { Show } from 'solid-js';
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
            <TimeZonePickerButton
              value={zone()}
              disabled={props.timeZone.pending}
              onPick={props.timeZone.setTimeZone}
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
