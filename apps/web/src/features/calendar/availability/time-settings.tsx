import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { DesktopAvailabilityTimeSettings } from '../views/availability-time-settings';
import { MobileAvailabilityTimeSettings } from '../views/mobile/availability-time-settings';
import type { AvailabilityTimeSettingsProps } from './time-controls';

/** One platform boundary for availability time fields in a dialog or sheet. */
export function AvailabilityTimeSettings(props: AvailabilityTimeSettingsProps) {
  return (
    <Show
      when={isTouchDevice()}
      fallback={<DesktopAvailabilityTimeSettings {...props} />}
    >
      <MobileAvailabilityTimeSettings {...props} />
    </Show>
  );
}
