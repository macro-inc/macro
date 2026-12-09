/** The listening area's settings: names, limits and timings, in one place. */

/** The owner of the area's state. */
export const owner = 'listening';

/** The name the agent's process serves this area under (`/local/listening`). */
export const routeName = 'listening';

/** The log stream sessions are recorded in: ids, counts and outcomes, never what was heard. */
export const logStream = 'listening';

/** The session listening now, in the run bucket: what the screen's indicator and `listeningNow` read. */
export const nowFile = 'now.json';

/** A session's files, under `state/log/listening/<id>/`: never committed. */
export const recordingFile = 'recording.wav';
export const resultFile = 'result.json';

/**
 * What the computer hears: the sound server's default sink, which the
 * agent's browser and desktop play into, as 16 kHz mono PCM16, the rate the
 * speech gateway takes.
 */
export const audio = { rate: 16_000, channels: 1, bytesPerSample: 2 };

/** Bytes of audio per second. */
export const bytesPerSecond =
  audio.rate * audio.channels * audio.bytesPerSample;

/**
 * Limits. A session lasts at most `mostMinutes`; it wakes the agent at most
 * `wakesPerSession` times for what it heard (its end always wakes it), and
 * a wake for the same reason waits `wakeGapSeconds` after the last one.
 */
export const limits = {
  mostMinutes: 10,
  wakesPerSession: 5,
  wakeGapSeconds: 30,
};

/**
 * Sounds are judged on overlapping windows of the one continuous capture:
 * `windowSeconds` long, one every `stepSeconds`, so nothing falls between
 * two windows and each sound is heard whole in at least one.
 */
export const windows = { windowSeconds: 10, stepSeconds: 8 };

/**
 * A window this quiet (RMS of PCM16 samples, about -44 dBFS) is silence and
 * goes to no model.
 */
export const silenceRms = 200;

/** How long the speech socket may take to open, and the sounds model to answer. */
export const timeouts = { speechOpenMs: 10_000, soundsMs: 30_000 };

/** The most of a transcript or sound list a wake shows. */
export const wakeChars = 2_000;
