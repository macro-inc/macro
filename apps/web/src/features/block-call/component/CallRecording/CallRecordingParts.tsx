import { formatLocale, t } from '@app/lib/i18n';
import { Tabs } from '@ui';
import type { PlayablePart } from '../../core/recording-parts';

/**
 * Picks which part of a recording its owner stopped and resumed plays; each
 * says when it was recorded. Parts also play one after another.
 */
export function CallRecordingParts(props: {
  parts: PlayablePart[];
  position: number;
  onSelect: (position: number) => void;
}) {
  const time = (ms: number) =>
    new Intl.DateTimeFormat(formatLocale(), { timeStyle: 'short' }).format(
      new Date(ms)
    );
  const options = () =>
    props.parts.map((part, position) => ({
      value: String(position),
      label: t('calls.detailRecordingPart', { number: position + 1 }),
      tooltip:
        part.stoppedMs === null
          ? time(part.startedMs)
          : t('calls.detailRecordingPartTime', {
              from: time(part.startedMs),
              to: time(part.stoppedMs),
            }),
    }));
  return (
    <div data-call-recording-parts class="flex min-w-0">
      <Tabs
        aria-label={t('calls.detailRecordingParts')}
        size="sm"
        options={options()}
        value={String(props.position)}
        onChange={(value) => props.onSelect(Number(value))}
      />
    </div>
  );
}
