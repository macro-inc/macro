import { t } from '@app/lib/i18n';
import { Tooltip } from '@ui';

/** Persistent in-call reminder that the call is recorded and transcribed. */
export function RecordingIndicator(props: { class?: string }) {
  return (
    <Tooltip label={t('calls.recordingDescription')} class={props.class}>
      <span
        data-call-recording-indicator
        role="status"
        aria-label={t('calls.recordingDescription')}
        class="inline-flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink"
      >
        <span aria-hidden="true" class="size-2 rounded-full bg-failure" />
        {t('calls.recording')}
      </span>
    </Tooltip>
  );
}
