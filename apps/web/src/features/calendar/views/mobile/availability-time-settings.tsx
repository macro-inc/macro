import { t } from '@app/lib/i18n';
import { createSignal } from 'solid-js';
import {
  type AvailabilityEdge,
  AvailabilityPhoneTime,
  type AvailabilityTimeSettingsProps,
} from '../../availability/time-controls';

export function MobileAvailabilityTimeSettings(
  props: AvailabilityTimeSettingsProps
) {
  const [active, setActive] = createSignal<AvailabilityEdge>();
  return (
    <div class="flex flex-col">
      <AvailabilityPhoneTime
        edge="start"
        label={t('calendar.copyAvailabilityStartTime')}
        value={props.startTime}
        format={props.format}
        open={active() === 'start'}
        onOpenChange={(open) => setActive(open ? 'start' : undefined)}
        onChange={props.onStartChange}
      />
      <AvailabilityPhoneTime
        edge="end"
        label={t('calendar.copyAvailabilityEndTime')}
        value={props.endTime}
        format={props.format}
        open={active() === 'end'}
        onOpenChange={(open) => setActive(open ? 'end' : undefined)}
        onChange={props.onEndChange}
      />
    </div>
  );
}
