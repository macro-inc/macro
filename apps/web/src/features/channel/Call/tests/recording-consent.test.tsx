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
        await options.finishLocalMediaSetup(
          room as unknown as Room,
          options.nextMediaSetupVersion(),
          preferences?.localTracks
        );
      },
      disconnect: async () => undefined,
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
      setMicrophoneEnabled: vi.fn(async () => undefined),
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

function token(callId: string) {
  return {
    callId,
    channelId: null,
    serverUrl: 'wss://example.com',
    token: 'rtc-token',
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

    fireEvent.click(
      await screen.findByRole('button', { name: 'Join with audio' })
    );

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

    fireEvent.click(
      await screen.findByRole('button', { name: 'Join with audio' })
    );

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
    fireEvent.click(screen.getByRole('button', { name: 'Join with audio' }));
    await waitFor(() =>
      expect(enabled(room.localParticipant.setCameraEnabled)).toBe(true)
    );
    expect(enabled(room.localParticipant.setMicrophoneEnabled)).toBe(false);
    expect(call.isAudioMuted()).toBe(true);
  });

  it('remembers consent for the same call only', async () => {
    const call = renderCall();
    await call.meetingSession.connectWithToken(token('call-1'));
    fireEvent.click(
      await screen.findByRole('button', { name: 'Join with audio' })
    );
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
});
