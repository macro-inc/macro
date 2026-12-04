import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import type { BackgroundEffect } from '@core/media/background-effect';
import { fireAndForget } from '@core/util/fireAndForget';
import { err, ok } from 'neverthrow';
import { createRoot, createSignal, type ParentProps } from 'solid-js';
import { createCallMediaPermissions } from '../../primitives/call-media-permissions';
import { createCallPin } from '../../primitives/create-call-pin';
import { createCallRecording } from '../../primitives/create-call-recording';
import { createRecordingConsent } from '../../primitives/create-recording-consent';

const params = new URLSearchParams(location.search);
if (params.has('layout'))
  localStorage.setItem('call.layout', JSON.stringify(params.get('layout')));
const callId = '00000000-0000-7000-8000-0000000ca110';
const channelId = '00000000-0000-7000-8000-00000000c0c0';
let permissions: ReturnType<typeof createCallMediaPermissions> | undefined;
let pin:
  | ReturnType<typeof createCallPin<(typeof participants)[number]>>
  | undefined;
const [backgroundEffect, setBackgroundEffect] = createSignal<BackgroundEffect>({
  type: 'none',
});
const [audioMuted, setAudioMuted] = createSignal(true);
const [connecting, setConnecting] = createSignal(
  params.get('connecting') === 'true'
);
window.addEventListener('fixture-connecting', () => setConnecting(true));
const [videoMuted, setVideoMuted] = createSignal(params.get('media') !== 'on');
const [screenSharing, setScreenSharing] = createSignal(
  ['local', 'both'].includes(params.get('share') ?? '')
);
const [shareAudio, setShareAudio] = createSignal(false);
const [left, setLeft] = createSignal(false);
const [sharedWithTeam, setSharedWithTeam] = createSignal(
  params.get('sharing') === 'team'
);
const [noiseSuppressed, setNoiseSuppressed] = createSignal(false);

function videoTrack(name: string, portrait = false) {
  const width = portrait ? 720 : 1280;
  const height = portrait ? 1280 : 720;
  const attached: HTMLCanvasElement[] = [];
  return {
    dimensions: { width, height },
    mediaStreamTrack: { getSettings: () => ({ width, height }) },
    attach() {
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      canvas.dataset.fixtureTrack = name;
      const context = canvas.getContext('2d');
      if (context) {
        context.fillStyle = '#303942';
        context.fillRect(0, 0, width, height);
        context.fillStyle = '#e4e6e8';
        context.font = '36px sans-serif';
        context.fillText(name, 40, 70);
      }
      attached.push(canvas);
      return canvas;
    },
    detach(element?: HTMLCanvasElement) {
      if (!element) return attached.splice(0);
      const index = attached.indexOf(element);
      return index < 0 ? [] : attached.splice(index, 1);
    },
  };
}
const [speakingIdentity, setSpeakingIdentity] = createSignal<string>();
window.addEventListener('fixture-speaker', (event) => {
  if (event instanceof CustomEvent)
    setSpeakingIdentity(event.detail || undefined);
});
const total = Number(params.get('count') ?? 2);
const participants = Array.from(
  { length: Math.max(0, total - 1) },
  (_, index) => {
    const identity =
      index === 0
        ? 'macro|member@example.com'
        : `macro|member${index + 1}@example.com`;
    const name = params.has('count')
      ? `Participant ${index + 1}`
      : 'Call participant';
    const camera = videoTrack(
      name,
      params.get('portrait') === 'true' && index === 0
    );
    const screen = videoTrack(`Shared screen ${index + 1}`);
    let volume = params.get('sdkVolume') === 'zero' ? 0 : 1;
    return {
      identity,
      name,
      isAgent: false,
      getTrackPublication(source: string) {
        if (source === 'microphone')
          return { isMuted: params.get('mic') !== 'on', isSubscribed: true };
        if (source === 'camera' && params.get('media') === 'on')
          return { track: camera, isMuted: false, isSubscribed: true };
        if (
          source === 'screen_share' &&
          ((['remote', 'both'].includes(params.get('share') ?? '') &&
            index === 0) ||
            (params.get('share') === 'remote-pair' && index < 2))
        )
          return { track: screen, isMuted: false, isSubscribed: true };
        return undefined;
      },
      getVolume: () => volume,
      setVolume: (value: number) => {
        volume = value;
      },
    };
  }
);
const listeners = new Map<string, Set<(...args: unknown[]) => void>>();
const localCamera = videoTrack('You');
const [previewCapture, setPreviewCapture] = createSignal<MediaStream>();
if (params.get('cameraPreview') === 'true') {
  fireAndForget(
    (async () =>
      setPreviewCapture(
        await navigator.mediaDevices.getUserMedia({ video: true })
      ))(),
    'camera-preview-fixture'
  );
}
const localParticipant = {
  identity: 'macro|me@example.com',
  getTrackPublication(source: string) {
    if (source === 'camera' && !videoMuted())
      return {
        track: {
          ...localCamera,
          mediaStream: params.has('processedPreview')
            ? undefined
            : previewCapture(),
          mediaStreamTrack: params.has('processedPreview')
            ? { readyState: 'ended' }
            : (previewCapture()?.getVideoTracks()[0] ??
              localCamera.mediaStreamTrack),
          getProcessor: params.has('processedPreview')
            ? () => ({ source: previewCapture()?.getVideoTracks()[0] })
            : undefined,
        },
        isMuted: false,
        isSubscribed: true,
      };
    return undefined;
  },
  publishData: async () => {},
};
const room = {
  on(name: string, listener: (...args: unknown[]) => void) {
    const group = listeners.get(name) ?? new Set();
    group.add(listener);
    listeners.set(name, group);
    return room;
  },
  off(name: string, listener: (...args: unknown[]) => void) {
    listeners.get(name)?.delete(listener);
    return room;
  },
  localParticipant,
};
window.addEventListener('fixture-reaction', () => {
  const payload = new TextEncoder().encode(
    JSON.stringify({ version: 1, emoji: '👍' })
  );
  for (const listener of listeners.get('dataReceived') ?? [])
    listener(
      payload,
      participants[0] ?? { identity: 'macro|member@example.com' },
      undefined,
      'macro.call.reaction.v1'
    );
});
async function captureMedia(
  device: 'microphone' | 'camera',
  enabled: boolean
): Promise<void> {
  await permissions?.capture(
    device,
    async () => {
      if (params.get('capture') === 'permissions' && enabled) {
        const permission = await navigator.permissions.query({
          name: device as PermissionName,
        });
        if (permission.state !== 'granted')
          throw new DOMException('Device blocked', 'NotAllowedError');
      } else if (params.get('capture') === 'true' && enabled) {
        const stream = await navigator.mediaDevices.getUserMedia({
          audio: device === 'microphone',
          video: device === 'camera',
        });
        stream.getTracks().forEach((track) => track.stop());
      } else if (
        (device === 'microphone'
          ? permissions?.microphone()
          : permissions?.camera()) === 'denied'
      ) {
        throw new DOMException('Device blocked', 'NotAllowedError');
      }
      if (device === 'microphone') setAudioMuted(!enabled);
      else setVideoMuted(!enabled);
    },
    () => true,
    async () => {
      if (device === 'microphone') setAudioMuted(true);
      else setVideoMuted(true);
    }
  );
}
// The join answer: the call is recorded unless `recording=off`, and
// `consent=ask` is a participant whose call owner asks them to agree before
// publishing. The real consent primitive gates every publish, as CallContext
// does.
const recordingConsent = createRecordingConsent();
const recorded = params.get('recording') !== 'off';
const joinsStopped = ['true', 'discarded'].includes(
  params.get('stopped') ?? ''
);
const joinsDiscarded = params.get('stopped') === 'discarded';
recordingConsent.connecting({
  callId,
  recordingEnabled: recorded && !joinsStopped,
  consentRequired: recorded && !joinsStopped && params.get('consent') === 'ask',
});
if (!recordingConsent.hasConsent(callId))
  recordingConsent.joined(callId, { microphone: true, camera: false });
// `recording=owner` joins as the call's owner, who may stop the recording;
// `recordingLatency=<ms>` is how long the server takes to answer a stop or
// resume (300 ms by default); `recordingStop=fail` refuses the stop, and the
// `fixture-recording-stopped`
// event is the owner stopping it from elsewhere. `stopped=true` joins after
// the owner stopped it; `recordingResume=fail` refuses a resume,
// `recordingResume=rollback` announces it and then the stop that undoes it
// before refusing it, `recordingResume=late-fail` answers it and, a moment
// later, announces the stop that undoes it as the server does when the
// recorder won't start, and the
// `fixture-recording-resumed` event (its detail: whether the owner asks
// consent) is the owner resuming it from elsewhere. As CallContext does, a
// resume takes down what someone who never agreed publishes and asks again.
// `recordingDiscard=fail` refuses a stop and delete, `stopped=discarded`
// joins after the owner deleted it, and the `fixture-recording-discarded`
// event is the owner deleting it from elsewhere.
function askConsentAgainOnResume(id: string, consentRequired: boolean) {
  const media = { microphone: !audioMuted(), camera: !videoMuted() };
  if (!recordingConsent.resumed(id, consentRequired, media)) return;
  fireAndForget(toggleAudio(false), 'call-fixture-consent-again');
  fireAndForget(toggleVideo(false), 'call-fixture-consent-again');
  setScreenSharing(false);
}
const recordingLatency = Number(params.get('recordingLatency') ?? 300);
const answerAfter = (ms: number) =>
  new Promise((resolve) => setTimeout(resolve, ms));
const recording = createRoot(() =>
  createCallRecording({
    connect: async () => {},
    activeCallId: () => callId,
    room: () => null,
    stopCallRecording: async (id) => {
      await answerAfter(recordingLatency);
      return params.get('recordingStop') === 'fail'
        ? err([{ code: 'INTERNAL_SERVER_ERROR', message: 'stop failed' }])
        : ok({ callId: id, stoppedAt: new Date().toISOString() });
    },
    resumeCallRecording: async (id) => {
      await answerAfter(recordingLatency);
      const outcome = params.get('recordingResume');
      if (outcome === 'late-fail')
        setTimeout(
          () =>
            window.dispatchEvent(
              new CustomEvent('fixture-recording-stopped', { detail: true })
            ),
          1_000
        );
      if (outcome === 'rollback') {
        // As the server does when the recorder won't start: everyone hears
        // of the resume, then of the stop that undoes it, then it fails.
        window.dispatchEvent(
          new CustomEvent('fixture-recording-resumed', { detail: false })
        );
        await new Promise((resolve) => setTimeout(resolve, 300));
        window.dispatchEvent(
          new CustomEvent('fixture-recording-stopped', { detail: true })
        );
      }
      if (outcome === 'fail' || outcome === 'rollback')
        return err([
          { code: 'INTERNAL_SERVER_ERROR', message: 'resume failed' },
        ]);
      return ok({ callId: id, resumedAt: new Date().toISOString() });
    },
    discardCallRecording: async (id) => {
      await answerAfter(recordingLatency);
      return params.get('recordingDiscard') === 'fail'
        ? err([{ code: 'INTERNAL_SERVER_ERROR', message: 'discard failed' }])
        : ok({
            callId: id,
            discardedAt: new Date().toISOString(),
            discardedBy: 'macro|owner@example.com',
          });
    },
    onStopped: recordingConsent.stopped,
    onResumed: askConsentAgainOnResume,
    onResumeFailed: () => toast.failure(t('calls.resumeRecordingFailed')),
  })
);
// `recording=stopped` joins a call whose owner already stopped its recording,
// having heard the stop.
async function joinFixtureCall() {
  await recording.connectWithToken({
    started: false,
    callId,
    channelId,
    participantId: 'macro|member@example.com',
    shareToken: null,
    token: 'fixture-token',
    roomName: callId,
    serverUrl: 'wss://fixture.invalid',
    recordingEnabled: recorded && !joinsStopped,
    consentRequired:
      recorded && !joinsStopped && params.get('consent') === 'ask',
    canStopRecording:
      recorded && !joinsStopped && params.get('recording') === 'owner',
    recordingStopped: recorded && joinsStopped,
    canResumeRecording:
      recorded && joinsStopped && params.get('recording') === 'owner',
    recordingDiscarded: recorded && joinsDiscarded,
  });
  if (params.get('recording') === 'stopped') recording.markStopped(callId);
}
fireAndForget(joinFixtureCall(), 'call-fixture-recording');
// Its detail: whether a resume that failed stopped it.
window.addEventListener('fixture-recording-stopped', (event) =>
  recording.markStopped(callId, (event as CustomEvent<boolean>).detail === true)
);
window.addEventListener('fixture-recording-discarded', () =>
  recording.markDiscarded(callId)
);
window.addEventListener('fixture-recording-resumed', (event) =>
  recording.markResumed(
    callId,
    (event as CustomEvent<boolean>).detail !== false
  )
);
function blockedByRecordingConsent(device?: 'microphone' | 'camera') {
  if (recordingConsent.hasConsent(callId)) return false;
  recordingConsent.attempted(callId, device);
  return true;
}
async function toggleAudio(enabled?: boolean) {
  const on = enabled ?? audioMuted();
  // As CallContext does: a mute ends any pending permission recovery.
  if (!on) permissions?.cancelRecovery('microphone');
  if (on && blockedByRecordingConsent('microphone')) return;
  await captureMedia('microphone', on);
}
async function toggleVideo(enabled?: boolean) {
  const on = enabled ?? videoMuted();
  if (!on) permissions?.cancelRecovery('camera');
  if (on && blockedByRecordingConsent('camera')) return;
  await captureMedia('camera', on);
}
const call = {
  activeCallId: () => callId,
  hasRecordingConsent: () => recordingConsent.hasConsent(callId),
  // As CallContext does: the notice belongs to a call still joined.
  recordingNoticeOpen: () => !left() && recordingConsent.noticeOpen(callId),
  consentToRecording: async () => {
    const media = recordingConsent.consent(callId);
    if (media.microphone) await toggleAudio(true);
    if (media.camera) await toggleVideo(true);
  },
  get pin() {
    pin ??= createCallPin({
      callId: () => callId,
      participants: () => participants,
      screens: () =>
        participants.filter(
          (participant) =>
            !!participant.getTrackPublication('screen_share')?.track
        ),
      screenSharing,
    });
    return pin;
  },
  callLifecycle: {
    getState: () => ({ t: 'active', call: { channelId, callId } }),
    onLeave: () => () => {},
    // Leaving, as the recording notice's Disconnect does; `leaveLatency=<ms>`
    // is how long the leave takes.
    leave: async () => {
      await answerAfter(Number(params.get('leaveLatency') ?? 0));
      setLeft(true);
      return { callEnded: false };
    },
  },
  leaveCall: async () => {},
  joinError: () => null,
  activeChannelId: () => channelId,
  isInCall: () => !left(),
  trackVersion: () => 0,
  connectionState: () => 'connected',
  room: () => room,
  remoteParticipants: () =>
    new Map(
      participants.map((participant) => [participant.identity, participant])
    ),
  isLocalSpeaking: () => false,
  isParticipantSpeaking: (participant: { identity: string }) =>
    speakingIdentity()
      ? participant.identity === speakingIdentity()
      : params.get('speaking') === 'true',
  isConnecting: connecting,
  isAudioMuted: audioMuted,
  microphonePermission: () => permissions?.microphone() ?? 'prompt',
  cameraPermission: () => permissions?.camera() ?? 'prompt',
  cancelMediaPermissionRecovery: (device: 'microphone' | 'camera') =>
    permissions?.cancelRecovery(device),
  isVideoMuted: videoMuted,
  isScreenSharing: screenSharing,
  toggleAudio,
  toggleVideo,
  toggleScreenShare: async () => {
    if (!screenSharing() && blockedByRecordingConsent()) return;
    setScreenSharing(!screenSharing());
  },
  shareScreenAudio: shareAudio,
  setShareScreenAudio: setShareAudio,
  audioInputDevices: () => [],
  audioOutputDevices: () =>
    params.has('output')
      ? [{ deviceId: 'default', label: 'Default output', kind: 'audiooutput' }]
      : [],
  videoInputDevices: () => [],
  activeAudioInputDeviceId: () => '',
  activeAudioOutputDeviceId: () => '',
  activeVideoInputDeviceId: () => '',
  switchAudioInput: async () => {},
  switchAudioOutput: async () => {},
  switchVideoInput: async () => {},
  isNoiseSuppressed: noiseSuppressed,
  toggleNoiseSuppression: async () => {
    setNoiseSuppressed(!noiseSuppressed());
  },
  backgroundEffect,
  setBackgroundEffect: async (effect: BackgroundEffect) => {
    setBackgroundEffect(effect);
  },
  isSharedWithTeam: sharedWithTeam,
  setSharedWithTeam,
  recording: {
    status: recording.status,
    pending: recording.pending,
    canStop: recording.canStop,
    stop: recording.stop,
    markStopped: recording.markStopped,
    canResume: recording.canResume,
    resume: recording.resume,
    markResumed: recording.markResumed,
    canDiscard: recording.canDiscard,
    discard: recording.discard,
    markDiscarded: recording.markDiscarded,
  },
};
export const CallProvider = (props: ParentProps) => props.children;
// The sharing menu flips the fixture's own flag; no request leaves the page.
export const useActiveCallTeamShare = () => ({
  canToggle: () => true,
  isPending: () => false,
  toggle: async () => setSharedWithTeam(!sharedWithTeam()),
});
export const useCallContext = () => {
  permissions ??= createCallMediaPermissions({
    onGranted: (device) =>
      device === 'microphone' ? toggleAudio(true) : toggleVideo(true),
  });
  return call;
};
export const useCallContextOptional = () => call;
