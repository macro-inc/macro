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
  /**
   * The owner's own stop or resume shows before the server said it
   * happened: the chip already says what it will be, and waits.
   */
  pending?: boolean;
  /**
   * Given only to someone who may stop and delete the recording, on a
   * surface without another way to: a button beside the chip asks to.
   */
  onDiscard?: () => void;
  class?: string;
}) {
  const [resumed, setResumed] = createSignal(false);
  const [notice, setNotice] = createSignal<RecordingChangeNotice>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(timer));
  createEffect(
    on(
      () => [props.status, props.pending === true] as const,
      ([status, pending], previous) => {
        // Only the wait ended: the change it showed stands.
        if (previous && previous[0] === status) return;
        clearTimeout(timer);
        // A change the server refused goes back without a word.
        const refused = previous?.[1] === true && !pending;
        const justResumed =
          !refused && status === 'recording' && previous?.[0] === 'stopped';
        setResumed(justResumed);
        // A delete, or a start after one, says so for a moment, as a resume
        // does.
        const change = refused
          ? undefined
          : recordingChangeNotice(status, previous?.[0]);
        setNotice(change);
        if (!justResumed && !change) return;
        timer = setTimeout(() => {
          setResumed(false);
          setNotice();
        }, RECORDING_RESUMED_MS);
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
    if (props.pending) return;
    if (props.status === 'recording') props.onStop?.();
    else props.onResume?.();
  };
  return (
    <Show when={recorded()}>
      {(status) => (
        <div class={cn('flex items-center gap-1', props.class)}>
          {/* An opaque backing the chip's own size: the owner's button face
              is see-through in dark mode, and a tile's border or speaking
              ring must never show through it. */}
          <div
            data-call-recording-backing
            class="flex items-center rounded-full bg-panel"
          >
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
                aria-busy={props.pending}
                // Not `disabled`: the waiting chip keeps its full ink, with a
                // spinner for its dot, and only ignores presses.
                aria-disabled={props.pending}
                onClick={run}
              >
                <RecordingStatusLabel
                  status={status()}
                  resumed={resumed()}
                  pending={props.pending}
                  notice={notice()}
                />
              </Button>
            </Show>
          </div>
          <Show when={props.onDiscard && props.status !== 'discarded'}>
            {/* Its own backing, for the same reason as the chip's. */}
            <div class="flex rounded-full bg-panel">
              <Button
                data-call-recording-discard
                variant="danger-ghost"
                size="icon-xs"
                tooltip={t('calls.deleteRecordingAction')}
                aria-label={t('calls.deleteRecordingAction')}
                onClick={() => props.onDiscard?.()}
              >
                <Trash class="size-3.5" />
              </Button>
            </div>
          </Show>
        </div>
      )}
    </Show>
  );
}
