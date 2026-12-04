import { t } from '@app/lib/i18n';
import {
  AvailabilityDesktopTime,
  type AvailabilityTimeSettingsProps,
} from '../availability/time-controls';

export function DesktopAvailabilityTimeSettings(
  props: AvailabilityTimeSettingsProps
) {
  return (
    <div class="flex flex-wrap items-end gap-3">
      <div class="flex min-w-32 flex-1 flex-col gap-2 text-sm font-medium text-ink-muted">
        <span>{t('calendar.copyAvailabilityStartTime')}</span>
        <AvailabilityDesktopTime
          edge="start"
          label={t('calendar.copyAvailabilityStartTime')}
          value={props.startTime}
          format={props.format}
          onChange={props.onStartChange}
        />
      </div>
      <div class="flex min-w-32 flex-1 flex-col gap-2 text-sm font-medium text-ink-muted">
        <span>{t('calendar.copyAvailabilityEndTime')}</span>
        <AvailabilityDesktopTime
          edge="end"
          label={t('calendar.copyAvailabilityEndTime')}
          value={props.endTime}
          format={props.format}
          onChange={props.onEndChange}
        />
      </div>
    </div>
  );
}
