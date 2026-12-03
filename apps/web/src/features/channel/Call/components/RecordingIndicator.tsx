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
 * on every screen, and once stopped it stays to offer Resume recording. For
 * everyone else a stop says so briefly, then the pill goes away until the
 * recording resumes.
 */
export function RecordingIndicator(props: {
  status: CallRecordingStatus;
  /** Given only to someone who may stop the recording: the pill asks to. */
  onStop?: () => void;
  /** Given only to someone who may resume it: the stopped pill resumes. */
  onResume?: () => void;
  /** A resume is under way. */
  resuming?: boolean;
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
  const action = (): PillAction | undefined => {
    if (props.status === 'recording' && props.onStop)
      return {
        run: props.onStop,
        tooltip: t('calls.stopRecording'),
        label: t('calls.recordingStopAction'),
      };
    if (props.status === 'stopped' && props.onResume)
      return {
        run: props.onResume,
        tooltip: t('calls.resumeRecording'),
        label: t('calls.recordingResumeAction'),
      };
    return undefined;
  };
  return (
    <Show when={props.status === 'recording' || justStopped() || action()}>
      <div class={cn('flex items-center', props.class)}>
        <Switch>
          <Match when={action()}>
            {(pill) => (
              <Button
                data-call-recording-indicator={props.status}
                variant="secondary"
                size="xs"
                tooltip={pill().tooltip}
                aria-label={pill().label}
                disabled={props.resuming}
                onClick={() => pill().run()}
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

type PillAction = { run: () => void; tooltip: string; label: string };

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
