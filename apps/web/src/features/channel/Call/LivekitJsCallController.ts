import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import type { CallTokenResponse } from '@service-call/client';
import {
  type AudioCaptureOptions,
  type ConnectionState,
  type LocalTrackPublication,
  type RemoteParticipant,
  Room,
  RoomEvent,
  type RoomOptions,
  Track,
  VideoPreset,
} from 'livekit-client';
import { batch } from 'solid-js';
import {
  type CallPrejoinTracks,
  type CallSessionConnectMetadata,
  stopPrejoinTracks,
} from './CallSessionController';
import { startReceiverStatsSampling } from './call-audio-receiver-stats';
import { traceCallMedia } from './call-media-telemetry';
import { createCallSounds } from './primitives/call-sounds';
import { startCallSpeakerDetection } from './primitives/call-speaker-detection';

type LivekitJsCallControllerState = {
  activeChannelId: string | null;
  activeCallId: string | null;
  connectionState: ConnectionState;
};

type LivekitJsCallControllerOptions = {
  room: () => Room | null;
  setRoom: (room: Room | null) => void;
  state: () => LivekitJsCallControllerState;
  currentMicrophoneCaptureOptions: () => AudioCaptureOptions;
  isActiveConnectionState: (state: ConnectionState) => boolean;
  cancelPendingMediaSetup: () => void;
  nextMediaSetupVersion: () => number;
  finishLocalMediaSetup: (
    room: Room,
    setupVersion: number,
    prejoinTracks?: CallPrejoinTracks,
    mediaSpan?: Span
  ) => Promise<void>;
  destroyProcessors: () => void;
  resetState: () => void;
  setConnectionState: (state: ConnectionState) => void;
  setActiveCall: (channelId: string | null, callId: string) => void;
  setDuplicateConnectCallId: (callId: string) => void;
  setInitialMediaState: (preferences?: CallSessionConnectMetadata) => void;
  setRemoteParticipants: (participants: Map<string, RemoteParticipant>) => void;
  clearOptimisticJoin: () => void;
  bumpTrackVersion: () => void;
  bumpSpeakerVersion: () => void;
  setScreenSharing: (value: boolean) => void;
  playSound: (event: 'join' | 'leave') => void;
};

/** Room options: the user's devices plus Macro's media quality settings. */
function callRoomOptions(
  microphoneCapture: AudioCaptureOptions,
  preferences?: CallSessionConnectMetadata
): RoomOptions {
  return {
    // Without these, every subscriber pulls each camera's top simulcast
    // layer even into a thumbnail or a hidden tab, and every publisher
    // encodes layers nobody watches. That spare traffic congests the link
    // the visible speaker and everyone's audio share. Subscribe to the
    // layer each tile shows, and stop encoding layers nobody subscribes to.
    adaptiveStream: {
      // Size layers by physical pixels, or Retina screens get a layer half
      // the tile's real width and video looks soft. Capped at 2 so 3x
      // phones don't ask for more than they can show.
      pixelDensity: 2,
    },
    dynacast: true,
    audioCaptureDefaults: {
      ...microphoneCapture,
      ...(preferences?.microphoneDeviceId
        ? { deviceId: { exact: preferences.microphoneDeviceId } }
        : {}),
    },
    videoCaptureDefaults: preferences?.cameraDeviceId
      ? { deviceId: { exact: preferences.cameraDeviceId } }
      : undefined,
    audioOutput: preferences?.speakerDeviceId
      ? { deviceId: preferences.speakerDeviceId }
      : undefined,
    publishDefaults: {
      // Noise-suppressed audio has a near-silent noise floor, which makes
      // Opus DTX (on by default) misread quiet speech onsets as silence and
      // clip them. Always-on frames cost little at speech bitrates.
      dtx: false,
      // LiveKit's default share encoding is 15 fps at 2.5 Mbps, so scrolling
      // and video in a share stutter. Its 1080p30 preset doubles both,
      // keeping the bits per frame; the encoder keeps the resolution and
      // drops frames when it runs short.
      screenShareEncoding: {
        maxBitrate: 5_000_000,
        maxFramerate: 30,
        priority: 'medium',
      },
      // The low layer would otherwise follow the top one up to 1.25 Mbps at
      // 30 fps. It feeds thumbnails and viewers on weak links, so keep it
      // at the old budget.
      screenShareSimulcastLayers: [
        new VideoPreset(1280, 720, 625_000, 15, 'medium'),
      ],
    },
    // LiveKit's page-leave handling also disconnects on `beforeunload`,
    // which fires when a navigation starts, before anything decides the
    // page will unload. The desktop app's native layer cancels most page
    // navigations and routes them in-app, and browsers keep the page for
    // mailto:, downloads and declined leave prompts, so the call dropped
    // while the user stayed. The controller disconnects on `pagehide`.
    disconnectOnPageLeave: false,
  };
}

export function createLivekitJsCallController(
  options: LivekitJsCallControllerOptions
) {
  let stopReceiverStatsSampling: (() => void) | null = null;
  let stopSpeakerDetection: (() => void) | null = null;
  let speakingParticipants: ReadonlySet<string> = new Set();
  let disposed = false;
  let connectGeneration = 0;
  const sounds = createCallSounds({
    room: options.room,
    play: options.playSound,
  });
  window.addEventListener('pagehide', disconnectOnPageHide);

  function isCurrentRoom(room: Room) {
    return !disposed && options.room() === room;
  }

  function stopReceiverStats() {
    stopReceiverStatsSampling?.();
    stopReceiverStatsSampling = null;
  }

  function stopSpeakers() {
    stopSpeakerDetection?.();
    stopSpeakerDetection = null;
    if (speakingParticipants.size === 0) return;
    speakingParticipants = new Set();
    options.bumpSpeakerVersion();
  }

  function syncParticipantMap(room: Room) {
    if (!isCurrentRoom(room)) return;
    options.setRemoteParticipants(new Map(room.remoteParticipants));
    options.bumpTrackVersion();
  }

  function attachRoomListeners(
    room: Room,
    call: Pick<CallTokenResponse, 'channelId' | 'callId'>
  ) {
    const bumpTrackVersion = () => {
      if (isCurrentRoom(room)) options.bumpTrackVersion();
    };

    room.on(RoomEvent.ConnectionStateChanged, (state: ConnectionState) => {
      if (!isCurrentRoom(room)) return;
      Telemetry.recordSample(
        'call.connection.state',
        {
          'call.connection.state': state,
          'channel.id': call.channelId ?? undefined,
          'call.id': call.callId,
        },
        Date.now()
      );
      // A terminal disconnect clears the UI state, but the current Room can
      // still report a late recovery. Restore its identity with the connection
      // state so audio and channel UI agree about which call is connected.
      batch(() => {
        if (options.isActiveConnectionState(state)) {
          options.setActiveCall(call.channelId, call.callId);
        }
        options.setConnectionState(state);
      });
    });

    room.on(RoomEvent.ParticipantConnected, () => syncParticipantMap(room));
    room.on(RoomEvent.ParticipantDisconnected, () => syncParticipantMap(room));

    room.on(RoomEvent.TrackSubscribed, bumpTrackVersion);
    room.on(RoomEvent.TrackUnsubscribed, bumpTrackVersion);
    room.on(RoomEvent.TrackPublished, bumpTrackVersion);
    room.on(RoomEvent.TrackUnpublished, bumpTrackVersion);
    room.on(RoomEvent.TrackMuted, bumpTrackVersion);
    room.on(RoomEvent.TrackUnmuted, bumpTrackVersion);
    room.on(RoomEvent.LocalTrackPublished, bumpTrackVersion);

    room.on(RoomEvent.LocalTrackUnpublished, (pub: LocalTrackPublication) => {
      if (!isCurrentRoom(room)) return;
      if (pub.source === Track.Source.ScreenShare) {
        options.setScreenSharing(false);
      }
      options.bumpTrackVersion();
    });

    room.on(RoomEvent.Disconnected, (reason?: unknown) => {
      if (!isCurrentRoom(room)) return;
      Telemetry.recordSample(
        'call.connection.disconnected',
        {
          // LiveKit's disconnect reason is a numeric enum, never a raw error.
          'call.connection.reason':
            typeof reason === 'number' ? reason : undefined,
          'channel.id': call.channelId ?? undefined,
          'call.id': call.callId,
        },
        Date.now()
      );
      stopSpeakers();
      options.resetState();
    });
  }

  function destroyRoom(room: Room) {
    room.removeAllListeners();
    if (!isCurrentRoom(room)) return;

    options.cancelPendingMediaSetup();
    stopReceiverStats();
    stopSpeakers();
    options.destroyProcessors();

    options.setRoom(null);
    options.resetState();
  }

  async function connect(
    tokenResponse: CallTokenResponse,
    preferences?: CallSessionConnectMetadata
  ) {
    let prejoinTracks = preferences?.localTracks;
    const span = Telemetry.span('call.connect');
    span.setAttr('call.id', tokenResponse.callId);
    try {
      prejoinTracks = await span.run(() =>
        connectRoom(tokenResponse, span, preferences)
      );
    } catch (error) {
      span.error('Call connection failed');
      throw error;
    } finally {
      span.end();
      stopPrejoinTracks(prejoinTracks);
    }
  }

  /** Returns the prejoin tracks it did not hand to media setup. */
  async function connectRoom(
    tokenResponse: CallTokenResponse,
    connectSpan: Span,
    preferences?: CallSessionConnectMetadata
  ): Promise<CallPrejoinTracks | undefined> {
    const prejoinTracks = preferences?.localTracks;
    if (disposed) return prejoinTracks;
    const existingRoom = options.room();
    const state = options.state();

    if (
      existingRoom &&
      state.activeChannelId === tokenResponse.channelId &&
      state.activeCallId === tokenResponse.callId &&
      options.isActiveConnectionState(state.connectionState)
    ) {
      // A duplicate join can arrive while LiveKit is already connected or
      // recovering its signaling connection. Do not call room.connect() again;
      // that replaces the SDK's reconnection attempt and can wedge the peer
      // connection until the user manually leaves/rejoins.
      console.debug('[call] ignoring duplicate connect for active room', {
        channelId: tokenResponse.channelId,
        state: state.connectionState,
      });
      options.setDuplicateConnectCallId(tokenResponse.callId);
      return prejoinTracks;
    }

    const generation = ++connectGeneration;

    // If switching channels, or if a previous disconnected room instance is
    // still hanging around after a failed reconnect, tear it down and build a
    // fresh Room. This gives retry/auto-rejoin the same clean slate as a manual
    // leave + join.
    if (existingRoom) {
      await existingRoom.disconnect();
      // An earlier leave may have cleared this room while we waited. The
      // latest join should still proceed; only a newer request supersedes it.
      if (disposed || generation !== connectGeneration) return prejoinTracks;
      destroyRoom(existingRoom);
    }

    const targetRoom = new Room(
      callRoomOptions(options.currentMicrophoneCaptureOptions(), preferences)
    );
    attachRoomListeners(targetRoom, {
      channelId: tokenResponse.channelId,
      callId: tokenResponse.callId,
    });
    options.setRoom(targetRoom);
    sounds.attach(targetRoom, tokenResponse.callId);
    options.setActiveCall(tokenResponse.channelId, tokenResponse.callId);

    try {
      await targetRoom.connect(tokenResponse.serverUrl, tokenResponse.token);
      if (!isCurrentRoom(targetRoom) || generation !== connectGeneration)
        return prejoinTracks;
      options.clearOptimisticJoin();
    } catch (e) {
      console.error('failed to connect to LiveKit room', e);
      destroyRoom(targetRoom);
      throw e;
    }

    // Sync participants that were already in the room when we connected.
    syncParticipantMap(targetRoom);
    sounds.joined(
      targetRoom,
      tokenResponse.callId,
      preferences?.recovery === true
    );

    stopSpeakers();
    stopSpeakerDetection = startCallSpeakerDetection(targetRoom, (speakers) => {
      if (!isCurrentRoom(targetRoom)) return;
      speakingParticipants = speakers;
      options.bumpSpeakerVersion();
    });

    // Sample receive-side decode stats for the life of the room; the sampler
    // flushes one summary analytics event when stopped at teardown.
    stopReceiverStats();
    stopReceiverStatsSampling = startReceiverStatsSampling(targetRoom, {
      channelId: tokenResponse.channelId ?? '',
      callId: tokenResponse.callId,
    });

    // Default to microphone on, video off as soon as the room is connected.
    options.setInitialMediaState(preferences);

    // Treat the LiveKit connection itself as the join success boundary. Local
    // media/device setup can be interrupted by OS-level flows (e.g. macOS
    // screenshot) or slow permission/device APIs; if we await it here, the
    // join mutation timeout can fire after the user is already in the room and
    // run failed-join cleanup, which calls DELETE /call/:channel and kicks the
    // user out. Run the non-critical setup in the background instead.
    const setupVersion = options.nextMediaSetupVersion();
    fireAndForget(
      finishMediaSetup(
        targetRoom,
        setupVersion,
        tokenResponse.callId,
        connectSpan,
        prejoinTracks
      ),
      'call-media'
    );
    return undefined;
  }

  async function finishMediaSetup(
    targetRoom: Room,
    setupVersion: number,
    callId: string,
    connectSpan: Span,
    prejoinTracks?: CallPrejoinTracks
  ) {
    try {
      await traceCallMedia(
        'setup',
        {
          'call.id': callId,
          'call.media.microphone_track': Boolean(prejoinTracks?.microphone),
          'call.media.camera_track': Boolean(prejoinTracks?.camera),
        },
        (mediaSpan) =>
          options.finishLocalMediaSetup(
            targetRoom,
            setupVersion,
            prejoinTracks,
            mediaSpan
          ),
        connectSpan
      );
    } catch {
      // The media span records a sanitized failure; joining still succeeds.
    }
  }

  async function disconnect(intentional = true) {
    connectGeneration += 1;
    if (!intentional) sounds.abandon();
    const room = options.room();
    if (room) options.cancelPendingMediaSetup();
    if (intentional) await sounds.leaving(room);
    if (!room) return;

    try {
      await room.disconnect();
    } finally {
      // Tear down only the session this disconnect captured: a slow
      // room.disconnect() can settle after the user has rejoined, and
      // destroying the replacement session would strand a live connection
      // the UI no longer tracks.
      destroyRoom(room);
    }
  }

  /**
   * Ends the call only when the page really goes away (unload or the
   * back-forward cache). Never `beforeunload`: see the Room options.
   */
  function disconnectOnPageHide(event: PageTransitionEvent) {
    connectGeneration += 1;
    const room = options.room();
    if (!room) return;
    // LiveKit reports every client-side disconnect as CLIENT_INITIATED; this
    // tells a page leave apart from a hangup in the call's trace.
    Telemetry.recordSample(
      'call.connection.page_leave',
      {
        'call.id': options.state().activeCallId ?? undefined,
        'page.persisted': event.persisted,
      },
      Date.now()
    );

    options.cancelPendingMediaSetup();
    stopReceiverStats();
    stopSpeakers();
    room
      .disconnect()
      .catch((error) => Telemetry.error(error, { surface: 'livekit-call' }));
  }

  function dispose() {
    disposed = true;
    window.removeEventListener('pagehide', disconnectOnPageHide);
    options.cancelPendingMediaSetup();
    stopReceiverStats();
    stopSpeakers();
    const room = options.room();
    if (!room) return;

    room
      .disconnect()
      .catch((error) => Telemetry.error(error, { surface: 'livekit-call' }));
    room.removeAllListeners();
  }

  return {
    connect,
    disconnect,
    dispose,
    isSpeaking: (identity: string) => speakingParticipants.has(identity),
  };
}
