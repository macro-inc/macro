import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { Show } from 'solid-js';
import { useCalendarTimeZone } from './calendar-time-zone';
import { MobileTimeZoneSettings } from './views/mobile/time-zone-settings';
import { DesktopTimeZoneSettings } from './views/time-zone-settings';

/** Settings › Calendar's time zone section, while the setting is on. */
export function CalendarTimeZoneSettings() {
  const timeZone = useCalendarTimeZone({ english: true });
  return (
    <Show when={timeZone.enabled()}>
      <Show
        when={isTouchDevice()}
        fallback={<DesktopTimeZoneSettings timeZone={timeZone} />}
      >
        <MobileTimeZoneSettings timeZone={timeZone} />
      </Show>
    </Show>
  );
}
