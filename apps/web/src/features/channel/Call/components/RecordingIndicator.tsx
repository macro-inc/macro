import { t } from '@app/lib/i18n';
import Trash from '@icon/system/regular/trash-simple.svg';
import { Button, cn, Tooltip } from '@ui';
import { createEffect, createSignal, on, onCleanup, Show } from 'solid-js';
import type { CallRecordingStatus } from '../primitives/create-call-recording';
import {
  type RecordedStatus,
  type RecordingChangeNotice,
  RecordingStatusLabel,
} from './RecordingStatus';

/** How long "Recording resumed" shows before it reads "Recording" again. */
const RECORDING_RESUMED_MS = 4000;

/** What the chip says for a moment after the recording changed. */
function recordingChangeNotice(
  status: CallRecordingStatus,
  previous: CallRecordingStatus | undefined
): RecordingChangeNotice | undefined {
  if (status === 'discarded' && previous && previous !== 'off')
    return 'deleted';
  if (status === 'recording' && previous === 'discarded') return 'started';
  return undefined;
}

/**
 * Says whether a recorded call is being recorded, for as long as the call
 * lasts: "Recording" with a red dot, or "Recording stopped" with a grey one
 * while its owner has stopped it. A call that is not recorded at all shows
 * nothing. For the call's owner the chip is also the way to stop the
 * recording, or to resume it once stopped; for everyone else it is a status.
 *
 * Every state draws the same element with the same box, so the chip never
 * moves or changes its frame as the recording stops and resumes: only its
 * dot and text change.
 */
export function RecordingIndicator(props: {
  status: CallRecordingStatus;
  /** Given only to someone who may stop the recording: the chip asks to. */
  onStop?: () => void;
  /** Given only to someone who may resume it: the stopped chip asks to. */
  onResume?: () => void;
  /** A resume is under way. */
  resuming?: boolean;
  /**
   * Given only to someone who may stop and delete the recording, on a
   * surface without another way to: a button beside the chip asks to.
   */
  onDiscard?: () => void;
  class?: string;
}) {
  const [resumed, setResumed] = createSignal(false);
  createEffect(
    on(
      () => props.status,
      (status, previous) => {
        const justResumed = status === 'recording' && previous === 'stopped';
        setResumed(justResumed);
        if (!justResumed) return;
        const timer = setTimeout(() => setResumed(false), RECORDING_RESUMED_MS);
        onCleanup(() => clearTimeout(timer));
      }
    )
  );
  // A delete, or a start after one, says so for a moment, as a resume does.
  const [notice, setNotice] = createSignal<RecordingChangeNotice>();
  createEffect(
    on(
      () => props.status,
      (status, previous) => {
        const change = recordingChangeNotice(status, previous);
        setNotice(change);
        if (!change) return;
        const timer = setTimeout(() => setNotice(), RECORDING_RESUMED_MS);
        onCleanup(() => clearTimeout(timer));
      }
    )
  );
  const recorded = (): RecordedStatus | undefined =>
    props.status === 'off' ? undefined : props.status;
  const owner = () => !!props.onStop || !!props.onResume;
  const description = () =>
    props.status === 'recording'
      ? t('calls.recordingDescription')
      : t('calls.recordingStoppedDescription');
  const resumeTooltip = () =>
    props.status === 'discarded'
      ? t('calls.startRecording')
      : t('calls.resumeRecording');
  const resumeLabel = () =>
    props.status === 'discarded'
      ? t('calls.recordingStartAction')
      : t('calls.recordingResumeAction');
  const run = () => {
    if (props.status === 'recording') props.onStop?.();
    else props.onResume?.();
  };
  return (
    <Show when={recorded()}>
      {(status) => (
        <div class={cn('flex items-center', props.class)}>
          <Show
            when={owner()}
            fallback={
              <Tooltip label={description()}>
                <span
                  data-call-recording-indicator={props.status}
                  role="status"
                  aria-label={description()}
                  class="inline-flex items-center gap-1.5 rounded-full bg-surface-2 px-2.5 py-1 text-xs font-medium text-ink"
                >
                  <RecordingStatusLabel
                    status={status()}
                    resumed={resumed()}
                    notice={notice()}
                  />
                </span>
              </Tooltip>
            }
          >
            <Button
              data-call-recording-indicator={props.status}
              variant="secondary"
              size="xs"
              tooltip={
                props.status === 'recording'
                  ? t('calls.stopRecording')
                  : resumeTooltip()
              }
              aria-label={
                props.status === 'recording'
                  ? t('calls.recordingStopAction')
                  : resumeLabel()
              }
              disabled={props.resuming}
              onClick={run}
            >
              <RecordingStatusLabel
                status={status()}
                resumed={resumed()}
                notice={notice()}
              />
            </Button>
          </Show>
          <Show when={props.onDiscard && props.status !== 'discarded'}>
            <Button
              data-call-recording-discard
              class="ml-1"
              variant="secondary"
              size="icon-xs"
              tooltip={t('calls.deleteRecordingAction')}
              aria-label={t('calls.deleteRecordingAction')}
              onClick={() => props.onDiscard?.()}
            >
              <Trash class="size-3.5 text-failure-ink" />
            </Button>
          </Show>
        </div>
      )}
    </Show>
  );
}
