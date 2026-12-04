/**
 * A listening session: one at a time, in the agent's own process, between
 * wakes. One continuous capture of the computer's sound feeds three things
 * at once: the recording, the speech gateway's streaming transcription, and
 * overlapping windows the sounds model judges. It wakes the agent only for
 * what matters (what it listens for, its name being said, its end), at most
 * `limits.wakesPerSession` times besides the end, and ends on its own at
 * `limits.mostMinutes`. Every port is given, so the decisions are testable
 * without sound, sockets or a model.
 */

import type { Clock } from '@macro-inc/muppet/utilities/time';
import type { Trace, TraceSpan } from '../../agent/trace.ts';
import { errorClass } from '../../context/log.ts';
import { fill } from '../../prompt/fill.ts';
import { queue } from '../credentials/runtime.ts';
import { rms, wav, windower } from './audio.ts';
import {
  bytesPerSecond,
  limits,
  silenceRms,
  wakeChars,
  windows,
} from './config.ts';
import type { SoundReport, SoundsQuestion } from './sounds.ts';
import addressedText from './wake-addressed.md' with { type: 'text' };
import endedText from './wake-ended.md' with { type: 'text' };
import heardText from './wake-heard.md' with { type: 'text' };
import transcriptionFailedText from './transcription-failed.md' with {
  type: 'text',
};
import type { EndReason, Now, Result, Start } from './wire.ts';

/** The computer's sound, as one stream of PCM until `stop`. */
export type Capture = {
  readonly chunks: AsyncIterable<Uint8Array>;
  readonly stop: () => void;
};

/** A final transcript of one stretch of speech; `start` is seconds from the first audio sent. */
export type Heard = { readonly text: string; readonly start: number };

/** The speech gateway's streaming transcription. */
export type Hearing = {
  readonly send: (pcm: Uint8Array) => void;
  /** Final transcripts, until `close` has flushed the last. */
  readonly heard: AsyncIterable<Heard>;
  readonly close: () => Promise<void>;
};

/** The session's WAV on this computer. */
export type Recording = {
  readonly path: string;
  readonly write: (pcm: Uint8Array) => void;
  /** Writes the header for what was written; the file is complete after it. */
  readonly finish: () => Promise<void>;
};

export type ListeningLogEntry = {
  readonly op: 'session';
  readonly session: string;
  readonly outcome:
    | 'started'
    | 'ended'
    | 'wake'
    | 'wake_capped'
    | 'window_skipped'
    | 'sounds_failed'
    | 'hearing_failed';
  readonly [field: string]: string | number | undefined;
};

export type ListeningPorts = {
  readonly capture: () => Capture;
  readonly hear: () => Promise<Hearing>;
  readonly sounds: (question: SoundsQuestion) => Promise<SoundReport>;
  readonly record: (session: string) => Recording;
  /** Resolves after `ms`: the session's limit. */
  readonly after: (ms: number) => Promise<void>;
  /** The session listening now, for the indicator; undefined clears it. */
  readonly showNow: (now: Now | undefined) => Promise<void>;
  /** Keeps a finished session's result beside its recording. */
  readonly keep: (result: Result) => Promise<void>;
  readonly clock: Clock;
  readonly trace: Trace;
  readonly log: (entry: ListeningLogEntry) => void;
  readonly newId: () => string;
  /** The agent's name, which wakes it when said. */
  readonly name: string;
};

/** Whether `text` says `name` as a word, in any case. */
export const saysName = (text: string, name: string): boolean => {
  const first = name.trim().split(/\s+/)[0] ?? '';
  if (first === '') return false;
  const escaped = first.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return new RegExp(
    `(^|[^\\p{L}\\p{N}])${escaped}($|[^\\p{L}\\p{N}])`,
    'iu'
  ).test(text);
};

/** Seconds to a tenth: what a result's times are kept to. */
const tenths = (seconds: number): number => Math.round(seconds * 10) / 10;

const cut = (text: string): string =>
  text.length > wakeChars ? `${text.slice(0, wakeChars)}… (cut)` : text;

const clockTime = (seconds: number): string => {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
};

const why = (reason: EndReason): string =>
  ({
    asked: 'you stopped it',
    limit: `it reached its ${limits.mostMinutes}-minute limit`,
    until: 'it reached the time you gave',
    failed: "the computer's sound stopped",
  })[reason];

/** Distinct entries, in the order first heard. */
const distinct = (entries: readonly string[]): string =>
  entries.length === 0 ? 'none' : cut([...new Set(entries)].join('; '));

export const listening = (ports: ListeningPorts) => {
  const wakes = queue<string>();
  let current:
    | {
        readonly now: Now;
        readonly stop: (reason: EndReason) => Promise<Result>;
      }
    | undefined;

  const run = (start: Start, endsAt: Temporal.Instant, span: TraceSpan) => {
    const id = ports.newId();
    const since = ports.clock.now();
    const now: Now = {
      id,
      purpose: start.purpose,
      ...(start.listenFor === undefined ? {} : { listenFor: start.listenFor }),
      since: since.toString(),
      endsAt: endsAt.toString(),
    };
    const result: Omit<Result, 'ended' | 'endedBecause' | 'recording'> & {
      wakes: number;
      transcription: Result['transcription'];
    } = {
      id,
      purpose: start.purpose,
      since: since.toString(),
      transcript: [],
      transcription: 'ok',
      sounds: [],
      music: [],
      heard: [],
      wakes: 0,
    };
    const lastWake = new Map<'heard' | 'addressed', number>();
    const capture = ports.capture();
    const recording = ports.record(id);
    const hearing = ports.hear();
    const cutWindow = windower(
      windows.windowSeconds * bytesPerSecond,
      windows.stepSeconds * bytesPerSecond
    );
    let audioBytes = 0;
    let windowsJudged = 0;
    let ending: Promise<Result> | undefined;

    const seconds = (): number => audioBytes / bytesPerSecond;
    const left = (): string =>
      `${Math.max(0, Math.ceil(endsAt.since(ports.clock.now()).total('minutes')))} minutes`;

    /** Wakes the agent for something heard, unless the session's wakes are spent or one just went out for the same. */
    const wakeFor = (kind: 'heard' | 'addressed', at: number, text: string) => {
      const last = lastWake.get(kind);
      if (last !== undefined && at - last < limits.wakeGapSeconds) return;
      if (result.wakes >= limits.wakesPerSession) {
        ports.log({ op: 'session', session: id, outcome: 'wake_capped', kind });
        return;
      }
      lastWake.set(kind, at);
      result.wakes += 1;
      ports.log({ op: 'session', session: id, outcome: 'wake', kind });
      wakes.push(text);
    };

    // One window judged at a time; a window that arrives while one is out
    // waits, and only the newest waits, so the model never falls behind the
    // sound by more than a window.
    let judging: Promise<void> = Promise.resolve();
    let waiting: { readonly pcm: Uint8Array; readonly at: number } | undefined;
    const judge = async (pcm: Uint8Array, at: number): Promise<void> => {
      windowsJudged += 1;
      try {
        const report = await ports.sounds({
          name: ports.name,
          purpose: start.purpose,
          ...(start.listenFor === undefined
            ? {}
            : { listenFor: start.listenFor }),
          seconds: windows.windowSeconds,
          wav: wav(pcm),
        });
        for (const sound of report.sounds) result.sounds.push({ at, sound });
        if (report.music !== null)
          result.music.push({ at, music: report.music });
        if (report.heard && start.listenFor !== undefined) {
          result.heard.push({ at, what: report.what });
          wakeFor(
            'heard',
            at,
            fill(heardText, {
              purpose: start.purpose,
              seconds: String(Math.round(at)),
              what: report.what,
              left: left(),
            })
          );
        }
      } catch (error) {
        ports.log({
          op: 'session',
          session: id,
          outcome: 'sounds_failed',
          error: errorClass(error),
        });
      }
    };
    const offer = (pcm: Uint8Array, at: number): void => {
      if (rms(pcm) < silenceRms) return;
      if (waiting !== undefined)
        ports.log({ op: 'session', session: id, outcome: 'window_skipped' });
      const first = waiting === undefined;
      waiting = { pcm, at };
      if (!first) return;
      judging = judging.then(async () => {
        const next = waiting;
        waiting = undefined;
        if (next !== undefined) await judge(next.pcm, next.at);
      });
    };

    /** Reads final transcripts until the hearing closes. */
    const transcribe = async (opened: Hearing): Promise<void> => {
      for await (const { text, start: at } of opened.heard) {
        if (text.trim() === '') continue;
        result.transcript.push({ at: tenths(at), text });
        if (saysName(text, ports.name)) {
          const around = result.transcript
            .slice(-3)
            .map((line) => `[${clockTime(line.at)}] ${line.text}`)
            .join('\n');
          wakeFor(
            'addressed',
            at,
            fill(addressedText, {
              purpose: start.purpose,
              seconds: String(Math.round(at)),
              said: cut(around),
              left: left(),
            })
          );
        }
      }
    };
    const transcribing = hearing.then(transcribe).catch((error: unknown) => {
      result.transcription = 'failed';
      ports.log({
        op: 'session',
        session: id,
        outcome: 'hearing_failed',
        error: errorClass(error),
      });
    });

    /** Feeds the capture to the recording, the hearing and the windows until it ends. */
    const pump = async (): Promise<void> => {
      const opened = await hearing.catch(() => undefined);
      // Read to the capture's end, which `stop` brings: what was captured
      // before it is recorded and heard whole.
      for await (const chunk of capture.chunks) {
        recording.write(chunk);
        opened?.send(chunk);
        audioBytes += chunk.byteLength;
        for (const window of cutWindow(chunk))
          offer(window, tenths(seconds() - windows.windowSeconds));
      }
    };

    // Never rejects: a capture that broke ends the session like one that stopped.
    const pumped = pump().catch(() => undefined);

    const stop = (reason: EndReason): Promise<Result> => {
      ending ??= (async () => {
        capture.stop();
        await pumped;
        await hearing.then((opened) => opened.close()).catch(() => undefined);
        await transcribing;
        await judging;
        await recording.finish();
        const ended: Result = {
          ...result,
          ended: ports.clock.now().toString(),
          endedBecause: reason,
          recording: recording.path,
        };
        current = undefined;
        await ports.showNow(undefined);
        await ports.keep(ended);
        span.set('listening.ended_because', reason);
        span.set('listening.audio_seconds', Math.round(seconds()));
        span.set('listening.windows_judged', windowsJudged);
        span.set('listening.transcript_lines', ended.transcript.length);
        span.set('listening.transcription', ended.transcription);
        span.set('listening.wakes', ended.wakes);
        ports.log({
          op: 'session',
          session: id,
          outcome: 'ended',
          reason,
          transcription: ended.transcription,
          seconds: Math.round(seconds()),
          windows: windowsJudged,
          wakes: ended.wakes,
        });
        // Stopped by the agent, it reads the result from the call; ended on
        // its own, the end is a wake.
        if (reason !== 'asked')
          wakes.push(
            fill(endedText, {
              purpose: start.purpose,
              why: why(reason),
              minutes: (seconds() / 60).toFixed(1),
              transcript: cut(
                ended.transcript
                  .map((line) => `[${clockTime(line.at)}] ${line.text}`)
                  .join('\n') ||
                  (ended.transcription === 'failed'
                    ? '(nothing transcribed)'
                    : '(no speech)')
              ),
              transcriptionNote:
                ended.transcription === 'failed'
                  ? transcriptionFailedText.trim()
                  : '',
              sounds: distinct(ended.sounds.map(({ sound }) => sound)),
              music: distinct(ended.music.map(({ music }) => music)),
              heard: distinct(ended.heard.map(({ what }) => what)),
              recording: recording.path,
            })
          );
        return ended;
      })();
      return ending;
    };

    span.set('listening.session_id', id);
    span.set('listening.listens_for', start.listenFor !== undefined);
    ports.log({ op: 'session', session: id, outcome: 'started' });
    const done = pumped.then(() =>
      ending === undefined ? stop('failed') : ending
    );
    const limit = start.until === undefined ? 'limit' : 'until';
    ports
      .after(endsAt.since(since).total('milliseconds'))
      .then(() => stop(limit))
      .catch(() => undefined);
    return { now, stop, done };
  };

  return {
    /** Starts a session; refused while one runs. */
    start: async (start: Start): Promise<Now> => {
      if (start.purpose.trim() === '') throw new Error('purpose: empty');
      if (current !== undefined)
        throw new Error(
          `already listening since ${current.now.since} (${current.now.purpose}): stopListening first`
        );
      const since = ports.clock.now();
      const most = since.add({ minutes: limits.mostMinutes });
      let endsAt = most;
      if (start.until !== undefined) {
        const until = Temporal.Instant.from(start.until);
        if (Temporal.Instant.compare(until, since) <= 0)
          throw new Error('until: already past');
        if (Temporal.Instant.compare(until, most) < 0) endsAt = until;
      }
      // The session's span lasts as long as it listens.
      let started: (now: Now) => void = () => undefined;
      let failed: (error: unknown) => void = () => undefined;
      const ready = new Promise<Now>((resolve, reject) => {
        started = resolve;
        failed = reject;
      });
      ports
        .trace('listening.session', async (span) => {
          const session = run(start, endsAt, span);
          current = { now: session.now, stop: session.stop };
          try {
            await ports.showNow(session.now);
          } catch (error) {
            // Never listen unseen: no indicator, no session.
            await session.stop('failed');
            throw error;
          }
          started(session.now);
          await session.done;
        })
        // A session that couldn't start says why; one that started already answered.
        .catch(failed);
      return ready;
    },
    /** Ends the session listening now and returns what it heard; undefined if none was. */
    stop: async (): Promise<Result | undefined> => current?.stop('asked'),
    now: (): Now | undefined => current?.now,
    /** The wakes sessions ask for. */
    wakes: wakes.iterable,
  };
};

export type Listening = ReturnType<typeof listening>;
