import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import {
  type CallSoundId,
  type NotificationSoundId,
  notificationSound,
} from '../core/sounds';

/** Loudest a tone gets at full volume; notification sounds stay gentle. */
const MAX_GAIN = 0.3;
const ATTACK_S = 0.005;
/** Lead time so the first tone is never scheduled in the past. */
const START_DELAY_S = 0.01;
/** A blocked resume or device switch must not queue a cue for the next gesture. */
const MAX_CUE_DELAY_MS = 250;

/**
 * Calls own an output; notifications keep using the system-default output.
 *
 * A chosen speaker is reached through a media element (the same output API
 * as LiveKit, which also covers browsers with HTMLMediaElement.setSinkId but
 * not AudioContext.setSinkId). A playing media element makes WebKit take the
 * iOS audio session for playback, which pauses other apps' music, while a bare
 * AudioContext only mixes with it. So the element plays only while a call has
 * a speaker chosen, and cues go straight to the default output otherwise.
 */
export function createSoundPlayer(outputDeviceId?: () => string | null) {
  let context: AudioContext | undefined;
  let stream: MediaStreamAudioDestinationNode | undefined;
  /**
   * The routed stream's only input, connected for the player's lifetime.
   * Safari loops the last few milliseconds a MediaStreamAudioDestinationNode
   * received once its last input disconnects (WebKit bug 275656), which
   * replayed each cue's tail as a beep for the rest of a call, so cues connect
   * and disconnect here instead of on the stream.
   */
  let bus: GainNode | undefined;
  let output: HTMLAudioElement | undefined;
  let routing: Promise<void> | undefined;
  let starting: Promise<void> | undefined;
  let disposed = false;
  /** Whether the context may stay running between cues. */
  let keepRunning = false;
  /** Cues waiting to start plus tones still sounding. */
  let busy = 0;
  /** Suspends not yet settled; the context may still report "running". */
  let suspending = 0;

  function audioContext(): AudioContext | undefined {
    if (disposed) return undefined;
    if (context) return context;
    if (typeof AudioContext === 'undefined') return undefined;
    const created = new AudioContext();
    // Safari interrupts the context when the OS takes the audio device (a
    // phone call, Siri), which starves the routed element and loops its last
    // audio as a suspend would. Our own suspends already paused it; the next
    // unlock resumes the context and restarts the element.
    created.addEventListener('statechange', () => {
      if (suspending > 0) return;
      if (created.state === 'running' || created.state === 'closed') return;
      output?.pause();
    });
    context = created;
    return context;
  }

  /** The speaker cues must reach, or null for the default output. */
  function chosenOutput(): string | null {
    if (!outputDeviceId || !('setSinkId' in HTMLMediaElement.prototype)) {
      return null;
    }
    return outputDeviceId() || null;
  }

  /** The element feeding the chosen speaker, created on first use. */
  function routedOutput(current: AudioContext): HTMLAudioElement {
    if (!stream || !bus || !output) {
      stream = current.createMediaStreamDestination();
      bus = current.createGain();
      bus.connect(stream);
      output = new Audio();
      output.srcObject = stream.stream;
    }
    return output;
  }

  async function routeOutput(): Promise<void> {
    // Serialize switches and re-read the selection after each await so an old
    // switch can never overwrite the newest speaker selection.
    while (!disposed && output) {
      const deviceId = chosenOutput();
      if (!deviceId) {
        // Hand the audio session back once no speaker is chosen.
        output.pause();
        return;
      }
      if (output.sinkId === deviceId) return;
      await output.setSinkId(deviceId);
    }
  }

  /** Tones scheduled before the element plays would be lost, so cues wait. */
  async function startOutput(element: HTMLAudioElement): Promise<void> {
    try {
      await element.play();
    } finally {
      starting = undefined;
    }
  }

  async function routeSerialized(): Promise<void> {
    if (routing) return routing;
    routing = routeOutput();
    try {
      await routing;
    } finally {
      routing = undefined;
    }
  }

  /** Start or stop the chosen speaker's element to match the selection. */
  async function syncOutput(): Promise<void> {
    if (disposed) return;
    if (!chosenOutput()) {
      // Hand the audio session back as soon as no speaker is chosen, even
      // while an earlier switch is still settling.
      output?.pause();
      return;
    }

    // A speaker chosen after audio was unlocked starts its element now, so
    // the call's first cue is not dropped while the element starts.
    const element = context ? routedOutput(context) : undefined;
    if (element?.paused) starting = startOutput(element);
    await Promise.all([starting, routeSerialized()]);
  }

  /**
   * A running AudioContext holds the device's audio output (on iOS, the audio
   * session, which keeps a backgrounded app awake), so it runs only while a
   * cue sounds or while its owner keeps it ready for the next one.
   */
  function release() {
    if (disposed || keepRunning || busy > 0 || !context) return;
    if (context.state === 'closed') return;
    // Suspending a suspended context is a no-op, and an unlock still settling
    // resumes first, so this always ends suspended.
    fireAndForget(suspend(context), 'audio-suspend');
  }

  /** WebKit reports "running" until a suspend settles, so track it here. */
  async function suspend(current: AudioContext): Promise<void> {
    suspending += 1;
    // A suspended context feeds the routed element nothing, and Safari then
    // loops the last audio it had; the next unlock starts the element again.
    output?.pause();
    try {
      await current.suspend();
    } finally {
      suspending -= 1;
    }
  }

  /** Keep the context running between cues, or suspend it once it is idle. */
  function setKeepRunning(keep: boolean) {
    keepRunning = keep;
    release();
  }

  function settle() {
    busy -= 1;
    release();
  }

  /** Call synchronously inside the gesture, before any network/media awaits. */
  async function unlock(): Promise<void> {
    const current = audioContext();
    if (!current || current.state === 'closed') return;
    // Start both gated APIs before awaiting either: syncOutput starts the
    // chosen speaker's element synchronously. "interrupted" also needs resume
    // on Safari after the OS temporarily takes the audio device.
    // A suspend still settling would win over a skipped resume.
    const resume =
      current.state === 'running' && suspending === 0
        ? undefined
        : current.resume();
    await Promise.all([resume, syncOutput()]);
  }

  async function play(
    id: NotificationSoundId | CallSoundId,
    volume: number
  ): Promise<void> {
    if (disposed || volume <= 0) return;
    busy += 1;
    try {
      await playCue(id, volume);
    } finally {
      settle();
    }
  }

  async function playCue(
    id: NotificationSoundId | CallSoundId,
    volume: number
  ): Promise<void> {
    await Telemetry.span('audio.cue.play', async (span) => {
      span.setAttr('audio.cue', id);
      const requestedAt = performance.now();
      let timeout: ReturnType<typeof setTimeout> | undefined;
      try {
        await Promise.race([
          unlock(),
          new Promise<void>((resolve) => {
            timeout = setTimeout(resolve, MAX_CUE_DELAY_MS);
          }),
        ]);
      } finally {
        clearTimeout(timeout);
      }
      const current = context;
      if (disposed || !current) return;
      const routed = chosenOutput() !== null;
      const destination = routed ? bus : current.destination;
      if (!destination) return;
      const expired = performance.now() - requestedAt >= MAX_CUE_DELAY_MS;
      const outputReady =
        !routed ||
        (output !== undefined && !output.paused && !starting && !routing);
      if (expired || current.state !== 'running' || !outputReady) {
        span.setAttr('audio.outcome', 'not-ready');
        return;
      }

      const sound = notificationSound(id);
      const start = current.currentTime + START_DELAY_S;
      for (const tone of sound.tones) {
        const toneStart = start + tone.start;
        const toneEnd = toneStart + tone.duration;
        const peak = (sound.gain ?? MAX_GAIN) * volume * tone.gain;
        const endGain =
          sound.decayRatio === undefined ? 0.0001 : peak * sound.decayRatio;

        const gain = current.createGain();
        gain.connect(destination);
        gain.gain.setValueAtTime(0, toneStart);
        gain.gain.linearRampToValueAtTime(peak, toneStart + ATTACK_S);
        if (tone.hold) {
          gain.gain.setValueAtTime(peak, toneStart + ATTACK_S + tone.hold);
        }
        gain.gain.exponentialRampToValueAtTime(endGain, toneEnd);

        const oscillator = current.createOscillator();
        oscillator.type = tone.wave;
        oscillator.frequency.setValueAtTime(tone.frequency, toneStart);
        if (tone.glideTo) {
          oscillator.frequency.exponentialRampToValueAtTime(
            tone.glideTo,
            toneEnd
          );
        }
        oscillator.connect(gain);
        busy += 1;
        oscillator.onended = () => {
          oscillator.disconnect();
          gain.disconnect();
          settle();
        };
        oscillator.start(toneStart);
        oscillator.stop(toneEnd);
      }
      span.setAttr('audio.outcome', 'played');
    });
  }

  async function dispose(): Promise<void> {
    disposed = true;
    if (output) {
      output.pause();
      output.srcObject = null;
    }
    if (context && context.state !== 'closed') await context.close();
  }

  return { unlock, play, syncOutput, setKeepRunning, dispose };
}

export type SoundPlayer = ReturnType<typeof createSoundPlayer>;

/** Notification sounds and settings previews share one context. */
export const NOTIFICATION_SOUND_PLAYER = createSoundPlayer();
export const playNotificationSound = NOTIFICATION_SOUND_PLAYER.play;
