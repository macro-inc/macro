import { t } from '@app/lib/i18n';
import { Button, cn, Tooltip } from '@ui';
import { createEffect, createSignal, on, onCleanup, Show } from 'solid-js';
import type { CallRecordingStatus } from '../primitives/create-call-recording';

/** How long "Recording stopped" shows before the indicator goes away. */
export const RECORDING_STOPPED_NOTICE_MS = 4000;

/**
 * Persistent in-call reminder that the call is recorded and transcribed, for
 * as long as it is. When its owner stops the recording, it says so briefly,
 * then goes away.
 */
export function RecordingIndicator(props: {
  status: CallRecordingStatus;
  /** The owner's Stop recording beside the pill (phones have no More menu). */
  onStop?: () => void;
  class?: string;
}) {
  const [justStopped, setJustStopped] = createSignal(false);
  createEffect(
    on(
      () => props.status,
      (status, previous) => {
        if (status !== 'stopped' || previous !== 'recording') {
          setJustStopped(false);
          return;
        }
        setJustStopped(true);
        const timer = setTimeout(
          () => setJustStopped(false),
          RECORDING_STOPPED_NOTICE_MS
        );
        onCleanup(() => clearTimeout(timer));
      }
    )
  );
  const label = () =>
    props.status === 'recording'
      ? t('calls.recordingDescription')
      : t('calls.recordingStopped');
  return (
    <Show when={props.status === 'recording' || justStopped()}>
      <div class={cn('flex items-center gap-1.5', props.class)}>
        <Tooltip label={label()}>
          <span
            data-call-recording-indicator={props.status}
            role="status"
            aria-label={label()}
            class="inline-flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink"
          >
            <Show
              when={props.status === 'recording'}
              fallback={t('calls.recordingStopped')}
            >
              <span aria-hidden="true" class="size-2 rounded-full bg-failure" />
              {t('calls.recording')}
            </Show>
          </span>
        </Tooltip>
        <Show when={props.status === 'recording' && props.onStop}>
          {(onStop) => (
            <Button variant="secondary" size="xs" onClick={() => onStop()()}>
              {t('calls.stopRecording')}
            </Button>
          )}
        </Show>
      </div>
    </Show>
  );
}
