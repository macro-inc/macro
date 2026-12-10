import { t } from '@app/lib/i18n';
import type { DateValue } from '@core/util/date';
import { formatRelativeTimestamp } from '@entity';
import ClockIcon from '@icon/system/regular/clock.svg';

/** When the team last emailed with a company or person, from synced workspace mail. */
export function RecordLastInteracted(props: { at: DateValue }) {
  return (
    <span class="inline-flex items-center gap-1 self-start text-xs text-ink-muted">
      <ClockIcon class="size-3" />
      {t('crmRecord.lastInteracted', {
        when: formatRelativeTimestamp(props.at),
      })}
    </span>
  );
}
