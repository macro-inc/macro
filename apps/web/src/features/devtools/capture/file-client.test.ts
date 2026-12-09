import { describe, expect, it } from 'vitest';
import type { CaptureFile } from './capture-file';
import { createFileClient } from './file-client';

const capture: CaptureFile = {
  version: 1,
  createdAt: '2026-12-09T02:00:00.000Z',
  app: { build: 'dev', mode: 'test', platform: 'web', url: '' },
  sources: [
    {
      id: 'logs',
      title: 'Logs',
      snapshot: null,
      events: [
        { seq: 1, at: 1000, source: 'logs', level: 'info', name: 'console' },
        { seq: 4, at: 4000, source: 'logs', level: 'error', name: 'uncaught' },
      ],
    },
    {
      id: 'cache',
      title: 'Cache',
      snapshot: { entries: 2 },
      events: [
        { seq: 2, at: 2000, source: 'cache', level: 'debug', name: 'call' },
        { seq: 3, at: 3000, source: 'cache', level: 'debug', name: 'call' },
      ],
    },
  ],
  rrweb: [
    { type: 4, timestamp: 1000 },
    { type: 2, timestamp: 1001 },
  ],
};

describe('createFileClient', () => {
  it('answers sources, snapshots and events from the file', async () => {
    const client = createFileClient(capture);

    expect(client.kind).toBe('file');
    expect(await client.sources()).toEqual([
      { id: 'logs', title: 'Logs', actions: [] },
      { id: 'cache', title: 'Cache', actions: [] },
    ]);
    expect(await client.snapshot('cache')).toEqual({ entries: 2 });
    expect(await client.snapshot('logs')).toBeNull();
    expect(await client.snapshot('not-in-the-file')).toBeNull();
    expect(await client.events('logs')).toEqual(capture.sources[0].events);
    expect(await client.events('not-in-the-file')).toEqual([]);
  });

  it('gives only the events after afterSeq', async () => {
    const client = createFileClient(capture);

    const newer = await client.events('cache', { afterSeq: 2 });
    const none = await client.events('cache', { afterSeq: 3 });

    expect(newer.map((event) => event.seq)).toEqual([3]);
    expect(none).toEqual([]);
  });

  it('gives the recording and all events in reported order as replay', async () => {
    const client = createFileClient(capture);

    const all = await client.events('replay');
    const newer = await client.events('replay', { afterSeq: 2 });

    expect(await client.snapshot('replay')).toEqual({ rrweb: capture.rrweb });
    expect(all.map((event) => event.seq)).toEqual([1, 2, 3, 4]);
    expect(newer.map((event) => event.seq)).toEqual([3, 4]);
  });

  it('rejects every action', async () => {
    const client = createFileClient(capture);

    await expect(client.act('cache', 'clear')).rejects.toThrow(
      'a capture file cannot run "clear" on "cache"'
    );
  });
});
