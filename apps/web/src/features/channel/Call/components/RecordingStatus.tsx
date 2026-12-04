import { t } from '@app/lib/i18n';
import { cn } from '@ui';
import { Spinner } from '@ui/components/Spinner';
import { Show } from 'solid-js';
import type { CallRecordingStatus } from '../primitives/create-call-recording';

/** The recording of a call that is recorded: running, or stopped by its owner. */
export type RecordedStatus = Exclude<CallRecordingStatus, 'off'>;

/**
 * The recording's dot: red while it records, grey while it is stopped, and
 * a spinner in its place while the owner's own stop or resume waits for the
 * server (`pending`). The spinner sits in a box the dot's size, so the chip
 * around it neither grows nor moves its text while it waits.
 */
export function RecordingStatusDot(props: {
  status: RecordedStatus;
  pending?: boolean;
}) {
  return (
    <Show
      when={props.pending}
      fallback={
        <span
          aria-hidden="true"
          data-call-recording-dot
          class={cn(
            'size-2 shrink-0 rounded-full',
            props.status === 'recording' ? 'bg-failure' : 'bg-ink-disabled'
          )}
        />
      }
    >
      <span
        aria-hidden="true"
        data-call-recording-dot
        class="flex size-2 shrink-0 items-center justify-center"
      >
        <Spinner size="sm" decorative class="size-3 shrink-0" />
      </span>
    </Show>
  );
}

/** A change to the recording a moment ago, beside a resume. */
export type RecordingChangeNotice = 'started' | 'deleted';

/**
 * The recording's dot and what it says: Recording, Recording resumed for a
 * moment after a resume, or Recording stopped. Any control that shows the
 * call's recording draws it, so they all read alike.
 */
export function RecordingStatusLabel(props: {
  status: RecordedStatus;
  /** It resumed a moment ago. */
  resumed: boolean;
  /** The owner's stop or resume waits for the server. */
  pending?: boolean;
  /** It was deleted, or started again after a delete, a moment ago. */
  notice?: RecordingChangeNotice;
}) {
  const text = () => {
    // Stopped and deleted: "Recording deleted" for a moment, then this.
    if (props.status === 'discarded')
      return props.notice === 'deleted'
        ? t('calls.recordingDeleted')
        : t('calls.notRecording');
    if (props.notice === 'started') return t('calls.recordingStarted');
    if (props.status === 'stopped') return t('calls.recordingStopped');
    return props.resumed ? t('calls.recordingResumed') : t('calls.recording');
  };
  return (
    <>
      <RecordingStatusDot status={props.status} pending={props.pending} />
      {text()}
    </>
  );
}
