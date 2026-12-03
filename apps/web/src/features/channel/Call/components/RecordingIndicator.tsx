import { t } from '@app/lib/i18n';
import { Button, cn, Tooltip } from '@ui';
import {
  createEffect,
  createSignal,
  Match,
  on,
  onCleanup,
  Show,
  Switch,
} from 'solid-js';
import type { CallRecordingStatus } from '../primitives/create-call-recording';

/** How long "Recording stopped" shows before the indicator goes away. */
export const RECORDING_STOPPED_NOTICE_MS = 4000;

/**
 * Persistent in-call reminder that the call is recorded and transcribed, for
 * as long as it is. For the call's owner the pill is also the way to stop it,
 * on every screen. When the recording stops, it says so briefly, then goes
 * away.
 */
export function RecordingIndicator(props: {
  status: CallRecordingStatus;
  /** Given only to someone who may stop the recording: the pill asks to. */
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
  const description = () =>
    props.status === 'recording'
      ? t('calls.recordingDescription')
      : t('calls.recordingStopped');
  // Later statuses (resuming a stopped recording) get their own action here.
  const stop = () => (props.status === 'recording' ? props.onStop : undefined);
  return (
    <Show when={props.status === 'recording' || justStopped()}>
      <div class={cn('flex items-center', props.class)}>
        <Switch>
          <Match when={stop()}>
            {(onStop) => (
              <Button
                data-call-recording-indicator={props.status}
                variant="secondary"
                size="xs"
                tooltip={t('calls.stopRecording')}
                aria-label={t('calls.recordingStopAction')}
                onClick={() => onStop()()}
              >
                <RecordingLabel status={props.status} />
              </Button>
            )}
          </Match>
          <Match when={true}>
            <Tooltip label={description()}>
              <span
                data-call-recording-indicator={props.status}
                role="status"
                aria-label={description()}
                class="inline-flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink"
              >
                <RecordingLabel status={props.status} />
              </span>
            </Tooltip>
          </Match>
        </Switch>
      </div>
    </Show>
  );
}

function RecordingLabel(props: { status: CallRecordingStatus }) {
  return (
    <Show
      when={props.status === 'recording'}
      fallback={t('calls.recordingStopped')}
    >
      <span aria-hidden="true" class="size-2 rounded-full bg-failure" />
      {t('calls.recording')}
    </Show>
  );
}
