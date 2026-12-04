import { t } from '@app/lib/i18n';
import { useCallContext } from '@channel/Call/CallContext';
import { createCallEventsEffect } from '@channel/Call/call-events';
import { RecordingChangeDialog } from '@channel/Call/components/RecordingChangeDialog';
import { RecordingIndicator } from '@channel/Call/components/RecordingIndicator';
import type { CallPanelState } from '@channel/Call/discussion/CallDiscussionContent';
import {
  createRecordingChangeConfirm,
  createRecordingDiscardConfirm,
  createResumeConfirmKind,
} from '@channel/Call/primitives/create-call-recording';
import { setNativeCallKitVideoOverlayMode } from '@channel/Call/use-callkit';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import Phone from '@icon/system/regular/phone-call.svg';
import PhoneDisconnect from '@icon/system/regular/phone-disconnect.svg';
import { Button } from '@ui';
import { type JSX, onMount } from 'solid-js';

/**
 * A meeting whose media runs on the native call screen, as channel calls do
 * in the iOS app. Opening the page shows that screen; behind it the page
 * keeps the meeting's chat, a way back to the call, and Leave. The native
 * screen doesn't show the recording, so the page does, and its owner stops,
 * resumes or deletes it here as from the browser call's pill.
 */
export function NativeMeetingCall(props: {
  onLeave: () => void;
  discussion: (panel: CallPanelState) => JSX.Element;
  /** Notices about the call, above its actions. */
  children?: JSX.Element;
}) {
  const recording = useCallContext().recording;
  // A native call has no web room whose metadata reports the owner stopping
  // or resuming the recording; the participant events do.
  createCallEventsEffect({
    onRecordingStopped: ({ callId, resumeFailed }) =>
      recording.markStopped(callId, resumeFailed),
    onRecordingResumed: ({ callId, consentRequired }) =>
      recording.markResumed(callId, consentRequired),
    onRecordingDiscarded: ({ callId }) => recording.markDiscarded(callId),
  });
  const stopRecording = createRecordingChangeConfirm({
    allowed: recording.canStop,
    change: recording.stop,
    onFailed: () => toast.failure(t('calls.stopRecordingFailed')),
  });
  const resumeRecording = createRecordingChangeConfirm({
    allowed: recording.canResume,
    change: recording.resume,
    onFailed: () => toast.failure(t('calls.resumeRecordingFailed')),
  });
  const resumeConfirmKind = createResumeConfirmKind(
    resumeRecording.open,
    () => recording.status() === 'discarded'
  );
  const discardRecording = createRecordingDiscardConfirm({
    recording,
    onFailed: () => toast.failure(t('calls.deleteRecordingFailed')),
  });
  const openCall = () =>
    fireAndForget(setNativeCallKitVideoOverlayMode('expanded'), 'meetings');
  onMount(openCall);

  return (
    <div class="flex h-full min-h-0 flex-col gap-3 touch:pt-(--mobile-content-inset-top)">
      {props.children}
      <RecordingIndicator
        status={recording.status()}
        onStop={
          recording.canStop() || recording.pending() === 'resume'
            ? stopRecording.request
            : undefined
        }
        onResume={
          recording.canResume() ||
          recording.pending() === 'stop' ||
          recording.pending() === 'discard'
            ? resumeRecording.request
            : undefined
        }
        pending={recording.pending() !== null}
        onDiscard={
          recording.canDiscard() ? discardRecording.request : undefined
        }
        class="px-(--mobile-chrome-gutter)"
      />
      <div class="flex gap-2 px-(--mobile-chrome-gutter)">
        <Button
          variant="ghost"
          size="lg"
          class="flex-1 bg-hover text-ink"
          onClick={openCall}
        >
          <Phone class="size-5" />
          {t('calls.openCall')}
        </Button>
        <Button
          variant="danger"
          size="lg"
          class="flex-1"
          onClick={props.onLeave}
        >
          <PhoneDisconnect class="size-5" />
          {t('calls.leave')}
        </Button>
      </div>
      <div class="flex min-h-0 flex-1 flex-col">
        {props.discussion({
          open: true,
          focusOnOpen: false,
          onClose: () => {},
        })}
      </div>
      <RecordingChangeDialog
        change="stop"
        open={stopRecording.open()}
        onOpenChange={stopRecording.setOpen}
        onConfirm={() =>
          fireAndForget(stopRecording.confirm(), 'call-stop-recording')
        }
      />
      <RecordingChangeDialog
        change={resumeConfirmKind()}
        open={resumeRecording.open()}
        onOpenChange={resumeRecording.setOpen}
        onConfirm={() =>
          fireAndForget(resumeRecording.confirm(), 'call-resume-recording')
        }
      />
      <RecordingChangeDialog
        change="discard"
        open={discardRecording.open()}
        onOpenChange={discardRecording.setOpen}
        onConfirm={() =>
          fireAndForget(discardRecording.confirm(), 'call-discard-recording')
        }
      />
    </div>
  );
}
