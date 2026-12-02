/**
 * @vitest-environment jsdom
 */

import type { CallTokenResponse } from '@service-call/client';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import type { Room } from 'livekit-client';
import type { JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CallSessionConnectMetadata } from '../CallSessionController';

type ControllerOptions = Parameters<
  typeof import('../LivekitJsCallController')['createLivekitJsCallController']
>[0];

const controller = vi.hoisted(() => ({
  options: undefined as ControllerOptions | undefined,
  rooms: [] as FakeRoom[],
  /** Runs before each new room's media setup, to hold setup mid-flight. */
  beforeSetup: undefined as ((room: FakeRoom) => void) | undefined,
}));
const permissions = vi.hoisted(() => ({
  onGranted: undefined as
    | ((device: 'microphone' | 'camera') => Promise<void>)
    | undefined,
}));

vi.mock('@app/lib/analytics', () => ({ analytics: { track: vi.fn() } }));
vi.mock('@core/context/channels', () => ({
  loadedChannel: () => undefined,
  useChannelDirectory: () => ({ lookup: () => undefined }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user-1' }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@core/util/reloadForNewerBuild', () => ({
  holdAutomaticReload: () => () => undefined,
}));
vi.mock('@queries/call/call', () => ({
  fetchActiveCall: vi.fn(),
  invalidateActiveCallQueries: vi.fn(async () => undefined),
  requestCallToken: vi.fn(),
  requestStartCallToken: vi.fn(),
  useLeaveCallMutation: () => ({ mutateAsync: vi.fn() }),
}));
vi.mock('../CallAudioSink', () => ({ CallAudioSink: () => null }));
vi.mock('../call-sound-player', () => ({
  createCallSoundPlayer: () => vi.fn(),
}));
vi.mock('../call-media-telemetry', () => ({
  traceCallMedia: (_name: string, _attrs: unknown, run: () => unknown) => run(),
}));
vi.mock('../microphone-blocked-toast', () => ({
  showMicrophoneBlockedToast: vi.fn(),
}));
vi.mock('../native-call-state', () => ({
  useMaybeNativeCallState: () => undefined,
}));
vi.mock('../use-callkit', () => ({
  isNativeCallEnabled: () => false,
  prepareNativeCallJoin: async () => async () => undefined,
  registerCallKitCallEndedHandler: () => () => undefined,
  endCallKitCall: vi.fn(),
  startNativeCallKitOutgoingCall: vi.fn(),
  syncNativeCallStateAfterLeave: vi.fn(),
}));
// The real permission state, with its recovery callback kept for the test.
vi.mock('../primitives/call-media-permissions', async (importActual) => {
  const actual =
    await importActual<typeof import('../primitives/call-media-permissions')>();
  return {
    ...actual,
    createCallMediaPermissions: (
      options?: Parameters<typeof actual.createCallMediaPermissions>[0]
    ) => {
      permissions.onGranted = options?.onGranted;
      return actual.createCallMediaPermissions(options);
    },
  };
});
vi.mock('../livekit-loader', async (importActual) => ({
  ...(await importActual<typeof import('../livekit-loader')>()),
  getLivekit: () => null,
  getKrisp: () => null,
  isKrispSupported: () => false,
  loadLivekit: async () => ({}),
  loadKrisp: async () => ({}),
}));
// Stands in for LiveKit's room connection with the real controller's order of
// calls into the call owner: room, call identity, initial media, media setup.
vi.mock('../LivekitJsCallController', () => ({
  createLivekitJsCallController: (options: ControllerOptions) => {
    controller.options = options;
    return {
      connect: async (
        token: CallTokenResponse,
        preferences?: CallSessionConnectMetadata
      ) => {
        const room = fakeRoom();
        controller.rooms.push(room);
        options.setRoom(room as unknown as Room);
        options.setActiveCall(token.channelId, token.callId);
        options.setConnectionState('connected' as never);
        options.setInitialMediaState(preferences);
        controller.beforeSetup?.(room);
        await options.finishLocalMediaSetup(
          room as unknown as Room,
          options.nextMediaSetupVersion(),
          preferences?.localTracks
        );
      },
      disconnect: async () => {
        options.setRoom(null);
      },
      dispose: () => undefined,
      isSpeaking: () => false,
    };
  },
}));

const { CallProvider, useCallContext } = await import('../CallContext');

type FakeRoom = ReturnType<typeof fakeRoom>;

function fakeRoom() {
  return {
    state: 'connected',
    localParticipant: {
      identity: 'user-1',
      setMicrophoneEnabled: vi.fn(async (_enabled: boolean) => undefined),
      setCameraEnabled: vi.fn(async () => undefined),
      setScreenShareEnabled: vi.fn(async () => undefined),
      publishTrack: vi.fn(async () => undefined),
      getTrackPublication: () => undefined,
    },
    on: vi.fn(),
    off: vi.fn(),
    getActiveDevice: () => undefined,
    switchActiveDevice: vi.fn(async () => true),
  };
}

/** A join answer; by default the call's owner asks for consent. */
function token(
  callId: string,
  recording: Pick<CallTokenResponse, 'recordingEnabled' | 'consentRequired'> = {
    recordingEnabled: true,
    consentRequired: true,
  }
) {
  return {
    callId,
    channelId: null,
    serverUrl: 'wss://example.com',
    token: 'rtc-token',
    ...recording,
  } as unknown as CallTokenResponse;
}

function liveTrack() {
  return { readyState: 'live', stop: vi.fn() } as unknown as MediaStreamTrack;
}

/** Whether a device was ever turned on in this room. */
function enabled(mock: ReturnType<typeof vi.fn>) {
  return mock.mock.calls.some((args) => args[0] === true);
}

function renderCall() {
  let call: ReturnType<typeof useCallContext> | undefined;
  const Capture = (): JSX.Element => {
    call = useCallContext();
    return null;
  };
  render(() => (
    <CallProvider>
      <Capture />
    </CallProvider>
  ));
  if (!call) throw new Error('CallProvider did not render');
  return call;
}

const NOTICE = { name: 'This call is recorded and transcribed' };

const findNotice = () => screen.findByRole('dialog', NOTICE);
const noticeShown = () => screen.queryByRole('dialog', NOTICE) !== null;

let motionStyles: HTMLStyleElement;

beforeEach(() => {
  controller.options = undefined;
  controller.rooms = [];
  controller.beforeSetup = undefined;
  permissions.onGranted = undefined;
  // jsdom loads no app CSS; without motion defaults a closed dialog waits
  // for an animation that never ends.
  motionStyles = document.createElement('style');
  motionStyles.textContent =
    '* { transition-duration: 0s; animation-name: none; }';
  document.head.append(motionStyles);
  vi.stubGlobal('scrollTo', vi.fn());
});

afterEach(() => {
  cleanup();
  motionStyles.remove();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

describe('recording consent', () => {
  it('joins with nothing published and shows the notice', async () => {
    const call = renderCall();
    const microphone = liveTrack();
    const camera = liveTrack();

    await call.meetingSession.connectWithToken(token('call-1'), {
      microphoneEnabled: true,
      cameraEnabled: true,
      localTracks: { microphone, camera },
    });

    const room = controller.rooms[0];
    expect(await findNotice()).toBeTruthy();
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(enabled(room.localParticipant.setCameraEnabled)).toBe(false);
    expect(room.localParticipant.publishTrack).not.toHaveBeenCalled();
    // The waiting room's capture is released, not published.
    expect(microphone.stop).toHaveBeenCalled();
    expect(camera.stop).toHaveBeenCalled();
    expect(call.isAudioMuted()).toBe(true);
    expect(call.isVideoMuted()).toBe(true);
  });

  it('publishes the chosen defaults once the participant consents', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'), {
      microphoneEnabled: true,
      cameraEnabled: false,
    });
    const room = controller.rooms[0];

    fireEvent.click(await screen.findByRole('button', { name: 'Agree' }));

    await waitFor(() => expect(call.isAudioMuted()).toBe(false));
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(true);
    expect(enabled(room.localParticipant.setCameraEnabled)).toBe(false);
    await waitFor(() => expect(noticeShown()).toBe(false));
  });

  it('keeps a muted default muted after consent', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'), {
      microphoneEnabled: false,
    });
    const room = controller.rooms[0];

    fireEvent.click(await screen.findByRole('button', { name: 'Agree' }));

    await waitFor(() => expect(noticeShown()).toBe(false));
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(call.isAudioMuted()).toBe(true);
  });

  it('stays listen-only after opting out until a toggle reopens the notice', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    const room = controller.rooms[0];

    fireEvent.click(await screen.findByRole('button', { name: 'Stay muted' }));
    await waitFor(() => expect(noticeShown()).toBe(false));

    await call.toggleAudio();
    expect(await findNotice()).toBeTruthy();
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(call.isAudioMuted()).toBe(true);

    fireEvent.click(screen.getByRole('button', { name: 'Stay muted' }));
    await waitFor(() => expect(noticeShown()).toBe(false));
    await call.toggleVideo();
    await call.toggleScreenShare();
    expect(await findNotice()).toBeTruthy();
    expect(enabled(room.localParticipant.setCameraEnabled)).toBe(false);
    expect(room.localParticipant.setScreenShareEnabled).not.toHaveBeenCalled();
    expect(call.isScreenSharing()).toBe(false);

    // Agreeing now turns on only what was last tried: the microphone attempt
    // was answered with Stay muted, and the join-time default with it.
    fireEvent.click(screen.getByRole('button', { name: 'Agree' }));
    await waitFor(() =>
      expect(enabled(room.localParticipant.setCameraEnabled)).toBe(true)
    );
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(call.isAudioMuted()).toBe(true);
  });

  it('remembers consent for the same call only', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    fireEvent.click(await screen.findByRole('button', { name: 'Agree' }));
    await waitFor(() => expect(noticeShown()).toBe(false));

    // Rejoining the same call publishes as before, without asking again.
    await call.meetingSession.connectWithToken(token('call-1'));
    const rejoined = controller.rooms[1];
    await waitFor(() =>
      expect(enabled(rejoined.localParticipant.setMicrophoneEnabled)).toBe(true)
    );
    expect(noticeShown()).toBe(false);

    // A different call asks again and publishes nothing first.
    await call.meetingSession.connectWithToken(token('call-2'));
    const other = controller.rooms[2];
    expect(await findNotice()).toBeTruthy();
    expect(enabled(other.localParticipant.setMicrophoneEnabled)).toBe(false);
  });

  it('blocks screen share before consent', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    const room = controller.rooms[0];
    fireEvent.click(await screen.findByRole('button', { name: 'Stay muted' }));
    await waitFor(() => expect(noticeShown()).toBe(false));

    await call.toggleScreenShare();

    expect(await findNotice()).toBeTruthy();
    expect(room.localParticipant.setScreenShareEnabled).not.toHaveBeenCalled();
    expect(call.isScreenSharing()).toBe(false);
  });

  it('shows the notice instead of publishing when permission recovers before consent', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    const room = controller.rooms[0];
    fireEvent.click(await screen.findByRole('button', { name: 'Stay muted' }));
    await waitFor(() => expect(noticeShown()).toBe(false));

    await permissions.onGranted?.('microphone');
    await permissions.onGranted?.('camera');

    expect(await findNotice()).toBeTruthy();
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(enabled(room.localParticipant.setCameraEnabled)).toBe(false);
    expect(call.isAudioMuted()).toBe(true);
    expect(call.isVideoMuted()).toBe(true);
  });

  it('gives an open notice to the call switched to, with its own defaults', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'), {
      microphoneEnabled: true,
      cameraEnabled: false,
    });
    await findNotice();

    await call.meetingSession.connectWithToken(token('call-2'), {
      microphoneEnabled: false,
      cameraEnabled: true,
    });
    const second = controller.rooms[1];
    fireEvent.click(await screen.findByRole('button', { name: 'Agree' }));

    await waitFor(() =>
      expect(enabled(second.localParticipant.setCameraEnabled)).toBe(true)
    );
    expect(enabled(second.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(call.isAudioMuted()).toBe(true);
    await waitFor(() => expect(noticeShown()).toBe(false));
  });

  it('closes the notice when the participant leaves', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    await findNotice();

    await call.meetingSession.disconnect();

    await waitFor(() => expect(noticeShown()).toBe(false));
  });

  it('keeps a muted choice through reconnects until a toggle asks again', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    fireEvent.click(await screen.findByRole('button', { name: 'Stay muted' }));
    await waitFor(() => expect(noticeShown()).toBe(false));

    await call.meetingSession.connectWithToken(token('call-1'), {
      recovery: true,
    });
    const recovered = controller.rooms[1];
    expect(noticeShown()).toBe(false);
    expect(enabled(recovered.localParticipant.setMicrophoneEnabled)).toBe(
      false
    );
    expect(call.isAudioMuted()).toBe(true);

    await call.toggleAudio();
    expect(await findNotice()).toBeTruthy();
    expect(enabled(recovered.localParticipant.setMicrophoneEnabled)).toBe(
      false
    );

    // A new join, unlike a reconnect, asks again.
    fireEvent.click(screen.getByRole('button', { name: 'Stay muted' }));
    await waitFor(() => expect(noticeShown()).toBe(false));
    await call.meetingSession.connectWithToken(token('call-1'));
    expect(await findNotice()).toBeTruthy();
  });

  it('leaves the microphone on when consent lands during media setup', async () => {
    const call = renderCall();
    const held: (() => void)[] = [];
    const hold = () =>
      new Promise<undefined>((resolve) => {
        held.push(() => resolve(undefined));
      });
    controller.beforeSetup = (room) => {
      // Hold setup's microphone-off, then consent's microphone-on.
      room.localParticipant.setMicrophoneEnabled
        .mockImplementationOnce(hold)
        .mockImplementationOnce(hold);
    };
    const connected = call.meetingSession.connectWithToken(token('call-1'), {
      microphoneEnabled: true,
    });
    await waitFor(() => expect(held).toHaveLength(1));
    const room = controller.rooms[0];

    fireEvent.click(await screen.findByRole('button', { name: 'Agree' }));
    await waitFor(() => expect(held).toHaveLength(2));
    // Setup resumes while consent's microphone is still turning on.
    held[0]();
    await connected;
    held[1]();

    await waitFor(() => expect(call.isAudioMuted()).toBe(false));
    const calls = room.localParticipant.setMicrophoneEnabled.mock.calls;
    expect(calls.map((args) => args[0])).toEqual([false, true]);
  });
});

describe('calls that do not ask for consent', () => {
  it('publish the chosen defaults at once and still say they are recorded', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(
      token('call-1', { recordingEnabled: true, consentRequired: false }),
      { microphoneEnabled: true, cameraEnabled: true }
    );
    const room = controller.rooms[0];

    await waitFor(() =>
      expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(true)
    );
    expect(call.isAudioMuted()).toBe(false);
    expect(call.isVideoMuted()).toBe(false);
    expect(call.hasRecordingConsent()).toBe(true);
    expect(call.isRecorded()).toBe(true);
    expect(noticeShown()).toBe(false);

    // Turning the microphone off and on again asks nothing either.
    await call.toggleAudio();
    await call.toggleAudio();
    expect(call.isAudioMuted()).toBe(false);
    expect(noticeShown()).toBe(false);
  });

  it('are not recorded when recording is off: no notice and no Recording pill', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(
      token('call-1', { recordingEnabled: false, consentRequired: false }),
      { microphoneEnabled: true }
    );
    const room = controller.rooms[0];

    await waitFor(() =>
      expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(true)
    );
    expect(call.isRecorded()).toBe(false);
    expect(noticeShown()).toBe(false);
  });

  it('follow each call: one that asks gates, the next that does not publishes', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    expect(await findNotice()).toBeTruthy();
    expect(call.hasRecordingConsent()).toBe(false);

    await call.meetingSession.connectWithToken(
      token('call-2', { recordingEnabled: true, consentRequired: false })
    );
    const second = controller.rooms[1];
    await waitFor(() =>
      expect(enabled(second.localParticipant.setMicrophoneEnabled)).toBe(true)
    );
    await waitFor(() => expect(noticeShown()).toBe(false));
    expect(call.hasRecordingConsent()).toBe(true);
  });
});
