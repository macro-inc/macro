import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { fixedClock } from '../../../context/test/fakes.ts';
import { queue } from '../../credentials/runtime.ts';
import { bytesPerSecond } from '../config.ts';
import { type Heard, listening, saysName } from '../session.ts';
import type { SoundReport, SoundsQuestion } from '../sounds.ts';
import type { Now, Result } from '../wire.ts';

/** One second of a loud square wave, as PCM16: well above the silence gate. */
const loudSecond = (): Uint8Array => {
  const pcm = new Uint8Array(bytesPerSecond);
  const view = new DataView(pcm.buffer);
  for (let sample = 0; sample < bytesPerSecond / 2; sample += 1)
    view.setInt16(sample * 2, sample % 40 < 20 ? 8000 : -8000, true);
  return pcm;
};

/** A session's world: sound the test plays, words it says, a sounds model it scripts, and a limit it fires. */
const world = (
  reports: SoundReport[],
  { hearingFails = false }: { readonly hearingFails?: boolean } = {}
) => {
  const sound = queue<Uint8Array>();
  const words = queue<Heard>();
  const asked: SoundsQuestion[] = [];
  const shown: (Now | undefined)[] = [];
  const kept: Result[] = [];
  const written: number[] = [];
  let finished = false;
  let fireLimit: () => void = () => undefined;
  const session = listening({
    capture: () => ({ chunks: sound.iterable, stop: () => sound.end() }),
    hear: async () => {
      if (hearingFails) throw new Error('speech gateway closed the socket');
      return {
        send: () => undefined,
        heard: words.iterable,
        close: async () => words.end(),
      };
    },
    sounds: async (question) => {
      asked.push(question);
      const report = reports.shift();
      if (report === undefined) throw new Error('no more reports');
      return report;
    },
    record: (id) => ({
      path: `/state/log/listening/${id}/recording.wav`,
      write: (pcm) => {
        written.push(pcm.byteLength);
      },
      finish: async () => {
        finished = true;
      },
    }),
    showNow: async (now) => {
      shown.push(now);
    },
    keep: async (result) => {
      kept.push(result);
    },
    clock: {
      ...fixedClock('2026-12-03T10:00:00Z'),
      sleep: () =>
        new Promise<void>((resolve) => {
          fireLimit = resolve;
        }),
    },
    trace: passthrough,
    log: () => undefined,
    newId: () => 'session-1',
    name: 'Ada Teammate',
  });
  return {
    session,
    sound,
    words,
    asked,
    shown,
    kept,
    written,
    finished: () => finished,
    fireLimit: () => fireLimit(),
  };
};

test('a session judges overlapping windows of one capture, wakes for what it listens for and its name, and stop returns what it heard', async () => {
  const listened = world([
    {
      sounds: ['frog croaking'],
      music: null,
      heard: true,
      what: 'A frog croaks twice.',
    },
    { sounds: ['rain'], music: 'slow piano', heard: false, what: '' },
  ]);
  const wakes = listened.session.wakes[Symbol.asyncIterator]();

  const now = await listened.session.start({
    purpose: 'Wolf asked me to note when the frogs start',
    listenFor: 'a frog croaking',
  });
  expect(now).toEqual({
    id: 'session-1',
    purpose: 'Wolf asked me to note when the frogs start',
    listenFor: 'a frog croaking',
    since: '2026-12-03T10:00:00Z',
    endsAt: '2026-12-03T10:10:00Z',
  });
  expect(listened.shown).toEqual([now]);

  // Ten seconds make the first window; eight more the second, which
  // overlaps it by two.
  for (let second = 0; second < 10; second += 1)
    listened.sound.push(loudSecond());
  const heard = await wakes.next();
  expect(heard.value).toContain('A frog croaks twice.');

  listened.words.push({ text: 'Ada, are you hearing this?', start: 11.2 });
  const addressed = await wakes.next();
  expect(addressed.value).toContain('[0:11] Ada, are you hearing this?');

  for (let second = 0; second < 8; second += 1)
    listened.sound.push(loudSecond());
  // The second window is judged before stop returns.
  const result = await listened.session.stop();
  if (result === undefined) throw new Error('the session had ended');

  expect(
    listened.asked.map(({ seconds, listenFor }) => ({ seconds, listenFor }))
  ).toEqual([
    { seconds: 10, listenFor: 'a frog croaking' },
    { seconds: 10, listenFor: 'a frog croaking' },
  ]);
  expect(result).toEqual({
    id: 'session-1',
    purpose: 'Wolf asked me to note when the frogs start',
    since: '2026-12-03T10:00:00Z',
    ended: '2026-12-03T10:00:00Z',
    endedBecause: 'asked',
    transcript: [{ at: 11.2, text: 'Ada, are you hearing this?' }],
    transcription: 'ok',
    sounds: [
      { at: 0, sound: 'frog croaking' },
      { at: 8, sound: 'rain' },
    ],
    music: [{ at: 8, music: 'slow piano' }],
    heard: [{ at: 0, what: 'A frog croaks twice.' }],
    recording: '/state/log/listening/session-1/recording.wav',
    wakes: 2,
  });
  expect(listened.written.reduce((sum, bytes) => sum + bytes, 0)).toBe(
    18 * bytesPerSecond
  );
  expect(listened.finished()).toBe(true);
  expect(listened.shown).toEqual([now, undefined]);
  expect(listened.kept).toEqual([result]);
  expect(listened.session.now()).toBeUndefined();
});

test('a session at its limit ends on its own and wakes the agent with what it heard', async () => {
  const listened = world([]);
  const wakes = listened.session.wakes[Symbol.asyncIterator]();
  await listened.session.start({ purpose: 'listen to the stand-up' });
  listened.words.push({ text: 'The deploy is green.', start: 3 });

  listened.fireLimit();
  const ended = await wakes.next();

  expect(ended.value).toContain('it reached its 10-minute limit');
  expect(ended.value).toContain('[0:03] The deploy is green.');
  expect(listened.kept.map(({ endedBecause }) => endedBecause)).toEqual([
    'limit',
  ]);
  expect(await listened.session.stop()).toBeUndefined();
});

test('a session whose transcription failed says so, never that nobody spoke', async () => {
  const listened = world([], { hearingFails: true });
  const wakes = listened.session.wakes[Symbol.asyncIterator]();
  await listened.session.start({ purpose: 'listen to the stand-up' });

  listened.fireLimit();
  const ended = await wakes.next();

  expect(ended.value).not.toContain('(no speech)');
  expect(ended.value).toContain('(nothing transcribed)');
  expect(ended.value).toContain('Transcription failed during this session');
  expect(listened.kept.map(({ transcription }) => transcription)).toEqual([
    'failed',
  ]);
});

test('one session at a time, with a purpose, ending in the future', async () => {
  const listened = world([]);
  await expect(listened.session.start({ purpose: ' ' })).rejects.toThrow(
    'purpose: empty'
  );
  await expect(
    listened.session.start({ purpose: 'x', until: '2026-12-03T09:00:00Z' })
  ).rejects.toThrow('until: already past');

  const now = await listened.session.start({
    purpose: 'listen to a song',
    until: '2026-12-03T10:03:00Z',
  });
  expect(now.endsAt).toBe('2026-12-03T10:03:00Z');
  await expect(listened.session.start({ purpose: 'another' })).rejects.toThrow(
    'already listening since 2026-12-03T10:00:00Z (listen to a song): stopListening first'
  );
  await listened.session.stop();
});

test('silence goes to no model, and the name is matched as a word', async () => {
  const listened = world([]);
  await listened.session.start({ purpose: 'listen for anything' });
  for (let second = 0; second < 18; second += 1)
    listened.sound.push(new Uint8Array(bytesPerSecond));
  await listened.session.stop();
  expect(listened.asked).toEqual([]);

  expect(saysName('hey ada, look', 'Ada Teammate')).toBe(true);
  expect(saysName('Adaptive bitrate', 'Ada Teammate')).toBe(false);
});
