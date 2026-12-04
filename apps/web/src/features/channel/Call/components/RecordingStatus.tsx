import { t } from '@app/lib/i18n';
import { cn } from '@ui';
import type { CallRecordingStatus } from '../primitives/create-call-recording';

/** The recording of a call that is recorded: running, or stopped by its owner. */
export type RecordedStatus = Exclude<CallRecordingStatus, 'off'>;

/** The recording's dot: red while it records, grey while it is stopped. */
export function RecordingStatusDot(props: { status: RecordedStatus }) {
  return (
    <span
      aria-hidden="true"
      data-call-recording-dot
      class={cn(
        'size-2 shrink-0 rounded-full',
        props.status === 'recording' ? 'bg-failure' : 'bg-ink-disabled'
      )}
    />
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
      <RecordingStatusDot status={props.status} />
      {text()}
    </>
  );
}
