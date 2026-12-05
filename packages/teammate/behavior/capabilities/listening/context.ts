/**
 * The listening area's context: in the agent's own process, the session and
 * its real ports (parec on the sound server's monitor, the speech gateway's
 * socket and the `listen` role's model through the relay, the recording on
 * disk); in a script's process, a client of the route the agent's process
 * serves. The only file of the area that touches the world.
 */
import { open } from 'node:fs/promises';
import { dirname } from 'node:path';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { z } from 'zod';
import { modelName } from '../../agent/pi/models.ts';
import { childEnvironment } from '../../context/children.ts';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import { hearing, openSpeech } from '../calls/context/speech-socket.ts';
import { queue } from '../credentials/runtime.ts';
import { wavHeader } from './audio.ts';
import {
  type ListeningCalls,
  listeningClient,
  listeningHandler,
} from './bridge.ts';
import {
  audio,
  logStream,
  nowFile,
  owner,
  recordingFile,
  resultFile,
  routeName,
  timeouts,
} from './config.ts';
import {
  type Capture,
  type Heard,
  type Hearing,
  type ListeningLogEntry,
  listening,
  type Recording,
} from './session.ts';
import { soundsAnswer, soundsRequest } from './sounds.ts';

/** What parec buffers before it writes: a tenth of a second, a speech frame's worth. */
const latencyMs = 100;
/** The sound server's monitor of its default sink, which the browser and desktop play into. */
const monitor = '@DEFAULT_MONITOR@';

const Transcript = z.object({
  type: z.string(),
  transcript: z.string().optional(),
  start: z.number().optional(),
});

/** parec on the monitor, as 16 kHz mono PCM16. */
const capture = (): Capture => {
  const recorder = Bun.spawn(
    [
      'parec',
      `--device=${monitor}`,
      '--raw',
      '--format=s16le',
      `--rate=${audio.rate}`,
      `--channels=${audio.channels}`,
      `--latency-msec=${latencyMs}`,
    ],
    {
      env: childEnvironment(process.env),
      stdin: 'ignore',
      stdout: 'pipe',
      stderr: 'ignore',
    }
  );
  return { chunks: recorder.stdout, stop: () => recorder.kill() };
};

/** The speech gateway's socket on the agent's relay: audio in, final transcripts out. */
const hear = async (base: Base): Promise<Hearing> => {
  const socket = await openSpeech(
    await base.relay(),
    'stt',
    hearing(base.config.identity.name),
    timeouts.speechOpenMs
  );
  const heard = queue<Heard>();
  let finalized: () => void = () => undefined;
  const flushed = new Promise<void>((resolve) => {
    finalized = resolve;
  });
  socket.on('message', (data) => {
    const parsed = Transcript.safeParse(JSON.parse(String(data)));
    if (!parsed.success) return;
    const { type, transcript, start } = parsed.data;
    if (type === 'final_transcript' && transcript !== undefined)
      heard.push({ text: transcript, start: start ?? 0 });
    if (type === 'session.finalized') finalized();
  });
  socket.on('close', () => {
    finalized();
    heard.end();
  });
  return {
    send: (pcm) => {
      if (socket.readyState !== socket.OPEN) return;
      socket.send(
        JSON.stringify({
          type: 'input_audio',
          audio: Buffer.from(pcm).toString('base64'),
        })
      );
    },
    heard: heard.iterable,
    close: async () => {
      if (socket.readyState === socket.OPEN) {
        socket.send(JSON.stringify({ type: 'session.finalize' }));
        // The last words come back before the session says it is finalized.
        await Promise.race([flushed, Bun.sleep(timeouts.speechOpenMs)]);
      }
      socket.close();
      heard.end();
    },
  };
};

/** The session's WAV: a header written over once the length is known. */
const record = (base: Base, session: string): Recording => {
  const path = base.join(base.state.log(owner), session, recordingFile);
  let bytes = 0;
  const opened = (async () => {
    await base.disk.makeDirectory(dirname(path));
    const file = await open(path, 'w');
    await file.write(wavHeader(0), 0, 44, 0);
    return file;
  })();
  // Writes in order, one at a time, never waited on by the capture.
  let writing: Promise<unknown> = opened;
  return {
    path,
    write: (pcm) => {
      const copy = pcm.slice();
      const at = 44 + bytes;
      bytes += copy.byteLength;
      writing = writing.then(async () =>
        (await opened).write(copy, 0, copy.byteLength, at)
      );
    },
    finish: async () => {
      await writing;
      const file = await opened;
      await file.write(wavHeader(bytes), 0, 44, 0);
      await file.close();
    },
  };
};

const makeCalls = (
  base: Base,
  changed: () => void
): ListeningCalls & {
  readonly wakes: () => AsyncIterable<string>;
  /** The end of the session listening now, if one is: in a script's process, never. */
  readonly listeningUntil: () => string | undefined;
} => {
  const side = base.side;
  if (side.kind === 'script')
    return {
      ...listeningClient({
        relay: base.relay,
        keyHeader,
        send: (request) => fetch(request),
      }),
      wakes: () => ({
        [Symbol.asyncIterator]: () => ({
          next: async () => ({ done: true, value: undefined }),
        }),
      }),
      listeningUntil: () => undefined,
    };

  const model = base.config.roles.listen.model;
  const session = listening({
    capture,
    hear: () => hear(base),
    sounds: async (question) => {
      if (model.provider !== 'google')
        throw new Error(
          `the listen role's model is ${modelName(model)}: only Google's models hear audio through Macro`
        );
      return base.trace(`chat ${modelName(model)}`, async (span) => {
        span.set('gen_ai.operation.name', 'chat');
        span.set('gen_ai.provider.name', model.provider);
        span.set('gen_ai.request.model', model.id);
        span.set('agent.role', 'listen');
        const relay = await base.relay();
        const response = await fetch(
          `${relay.url}/brain/google/v1beta/models/${model.id}:generateContent`,
          {
            method: 'POST',
            headers: {
              'content-type': 'application/json',
              authorization: `Bearer ${relay.token}`,
            },
            body: JSON.stringify(soundsRequest(question)),
            signal: AbortSignal.timeout(timeouts.soundsMs),
          }
        );
        if (!response.ok) {
          span.fail?.(`http_${response.status}`);
          throw new Error(`the sounds model answered HTTP ${response.status}`);
        }
        const answered = soundsAnswer(await response.json());
        span.set('gen_ai.usage.input_tokens', answered.inputTokens);
        span.set('gen_ai.usage.output_tokens', answered.outputTokens);
        return answered.report;
      });
    },
    record: (id) => record(base, id),
    after: (ms) => Bun.sleep(ms),
    showNow: async (now) => {
      const path = base.join(base.state.run(owner), nowFile);
      if (now === undefined) await base.disk.remove(path);
      else await base.disk.write(path, `${JSON.stringify(now)}\n`);
      changed();
    },
    keep: (result) =>
      base.disk.write(
        base.join(base.state.log(owner), result.id, resultFile),
        `${JSON.stringify(result, null, 2)}\n`
      ),
    clock: base.clock,
    trace: base.trace,
    // A log line that can't be written must not end a session.
    log: (entry: ListeningLogEntry) => {
      base.log.event(logStream, entry).catch(() => undefined);
    },
    newId: () => Bun.randomUUIDv7(),
    name: base.config.identity.name,
  });
  const calls: ListeningCalls = {
    start: session.start,
    stop: session.stop,
    now: async () => session.now(),
  };
  side.serve(routeName, listeningHandler(calls));
  return {
    ...calls,
    wakes: () => session.wakes,
    listeningUntil: () => session.now()?.endsAt,
  };
};

/** One session per context: the agent's process listens once at a time. */
const made = new WeakMap<Base, ReturnType<typeof makeCalls>>();

export const listeningPorts = (base: Base, changed: () => void) => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const ports = makeCalls(base, changed);
  made.set(base, ports);
  return ports;
};

/**
 * What the listening area adds to the agent's context. `changed` is told
 * when a session starts or ends, for the status line that shows it.
 */
export const listeningContext = (base: Base, changed: () => void) => {
  const { wakes, listeningUntil, ...listening } = listeningPorts(base, changed);
  return behavior<Base>().decorate({
    listening,
    listeningWakes: wakes,
    listeningUntil,
  });
};

export type ListeningContext = ContextOf<ReturnType<typeof listeningContext>>;
