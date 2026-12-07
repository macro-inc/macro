import { describe, expect, test } from 'bun:test';
import { homeSwitches } from '../home-switches.ts';
import type { Trace } from '../trace.ts';

const log = '/home/macro/agent/.local/state/macro-home/activations.jsonl';

const recording = () => {
  const spans: {
    name: string;
    attributes: Record<string, string | number | boolean>;
    failed?: string;
  }[] = [];
  const trace: Trace = async (name, run) => {
    const span: (typeof spans)[number] = { name, attributes: {} };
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

const memoryDisk = (files: Record<string, string>) => ({
  files,
  read: async (path: string) => files[path],
  write: async (path: string, text: string) => {
    files[path] = text;
  },
});

const switched = JSON.stringify({
  kind: 'activation',
  source: 'switch',
  generation: 'home-manager-4-link',
  at: 1_796_400_000_000,
  activationMs: 840,
  packages: 3,
  added: ['cowsay-3.8.4'],
  removed: [],
});
const failedRebuild = JSON.stringify({
  kind: 'rebuild',
  outcome: 'failed',
  at: 1_796_400_100_000,
  durationMs: 61_000,
});

describe('homeSwitches', () => {
  test('exports each new record once, as its span, and skips what it read before', async () => {
    const disk = memoryDisk({ [log]: `${switched}\n` });
    const { spans, trace } = recording();
    const report = homeSwitches({ disk, trace, log });

    expect(await report()).toBe(1);
    expect(spans).toEqual([
      {
        name: 'agent.home.switch',
        attributes: {
          'agent.home.source': 'switch',
          'agent.home.generation': 'home-manager-4-link',
          'agent.home.at': 1_796_400_000_000,
          'agent.home.activation_ms': 840,
          'agent.home.packages': 3,
          'agent.home.added': 1,
          'agent.home.removed': 0,
          'agent.home.added_names': 'cowsay-3.8.4',
        },
      },
    ]);

    expect(await report()).toBe(0);
    disk.files[log] = `${switched}\nnot json\n${failedRebuild}\n`;
    expect(await report()).toBe(1);
    expect(spans.at(-1)).toEqual({
      name: 'agent.home.rebuild',
      attributes: {
        'agent.home.outcome': 'failed',
        'agent.home.at': 1_796_400_100_000,
        'agent.home.duration_ms': 61_000,
      },
      failed: 'rebuild',
    });
  });

  test('reads a log started again from its start, and nothing without one', async () => {
    const disk = memoryDisk({ [`${log}.cursor`]: '5\n' });
    const { spans, trace } = recording();
    const report = homeSwitches({ disk, trace, log });

    expect(await report()).toBe(0);
    disk.files[log] = `${switched}\n`;
    expect(await report()).toBe(1);
    expect(spans.map(({ name }) => name)).toEqual(['agent.home.switch']);
  });
});
