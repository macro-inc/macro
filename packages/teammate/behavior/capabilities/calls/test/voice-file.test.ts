import { expect, test } from 'bun:test';
import type { Trace } from '../../../agent/trace.ts';
import type { Ran } from '../../../context/shell.ts';
import { readVoiceFile } from '../voice-file.ts';

const ran = (code: number, stdout = ''): Ran => ({ code, stdout, stderr: '' });
const local = '{ "model": "aura-2-thalia-en" }';
const chosen = '{ "model": "aura-2-orion-en" }';

type Span = {
  name: string;
  attributes: Record<string, string | number | boolean>;
  failed?: string;
};

const recording = () => {
  const spans: Span[] = [];
  const trace: Trace = (name, run) => {
    const span: Span = { name, attributes: {} };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.attributes[key] = value;
      },
      traceparent: () => undefined,
      fail: (category) => {
        span.failed = category;
      },
    });
  };
  return { spans, trace };
};

test("a call's voice is the one Macro committed since the checkout's last pull: fetched, then read on the remote's main", async () => {
  const { spans, trace } = recording();
  const asked: string[][] = [];
  const read = await readVoiceFile({
    git: async (args) => {
      asked.push([...args]);
      return args[0] === 'fetch' ? ran(0) : ran(0, chosen);
    },
    readLocal: async () => local,
    trace,
    fetch: true,
  });
  expect(read).toEqual({ text: chosen });
  expect(asked).toEqual([
    ['fetch', '--quiet', 'origin', 'main'],
    ['show', 'refs/remotes/origin/main:config/voice.json'],
  ]);
  expect(spans).toEqual([
    {
      name: 'agent.voice_read',
      attributes: {
        'agent.voice.fetch': 'done',
        'agent.voice.source': 'remote',
      },
    },
  ]);
});

test('settings read the remote main as last fetched, with no fetch', async () => {
  const { spans, trace } = recording();
  const asked: string[][] = [];
  const read = await readVoiceFile({
    git: async (args) => {
      asked.push([...args]);
      return ran(0, chosen);
    },
    readLocal: async () => local,
    trace,
    fetch: false,
  });
  expect(read).toEqual({ text: chosen });
  expect(asked).toEqual([
    ['show', 'refs/remotes/origin/main:config/voice.json'],
  ]);
  expect(spans[0]?.attributes['agent.voice.fetch']).toBe('skipped');
});

test('a remote main with no voice file is the default voice, not the checkout', async () => {
  const { trace } = recording();
  const read = await readVoiceFile({
    git: async (args) => (args[0] === 'show' ? ran(128) : ran(0)),
    readLocal: async () => local,
    trace,
    fetch: true,
  });
  expect(read).toEqual({ text: undefined });
});

test('a failed fetch reads the remote main as last fetched, and says so on a failed span', async () => {
  const { spans, trace } = recording();
  const read = await readVoiceFile({
    git: async (args) => (args[0] === 'fetch' ? ran(128) : ran(0, chosen)),
    readLocal: async () => local,
    trace,
    fetch: true,
  });
  expect(read).toEqual({
    text: chosen,
    problem:
      'config/voice.json: the fetch exited 128, read refs/remotes/origin/main as last fetched, which may miss a voice change since',
  });
  expect(spans).toEqual([
    {
      name: 'agent.voice_read',
      attributes: {
        'agent.voice.fetch': 'failed',
        'agent.voice.source': 'remote',
      },
      failed: 'fetch_failed',
    },
  ]);
});

test("without the remote, the checkout's copy is read, and says so on a failed span", async () => {
  const { spans, trace } = recording();
  const read = await readVoiceFile({
    git: async () => {
      throw new Error('no git');
    },
    readLocal: async () => local,
    trace,
    fetch: true,
  });
  expect(read).toEqual({
    text: local,
    problem:
      "config/voice.json: the fetch failed: Error, git show failed: Error, read the checkout's copy, which a voice change reaches only at the next pull",
  });
  expect(spans).toEqual([
    {
      name: 'agent.voice_read',
      attributes: {
        'agent.voice.fetch': 'failed',
        'agent.voice.source': 'checkout',
      },
      failed: 'remote_unread',
    },
  ]);
});
