import {
  createLocalClient,
  devtoolsEvent,
  registerDevtoolsSource,
  setDevtoolsActive,
} from '@app/lib/devtools';
import { afterEach, describe, expect, it } from 'vitest';
import { buildCapture, captureFileSchema } from './capture-file';
import { createCaptureBuffer } from './recorder';

const META = 4;
const FULL_SNAPSHOT = 2;
const INCREMENTAL = 3;

describe('buildCapture', () => {
  const cleanups: (() => void)[] = [];

  afterEach(() => {
    for (const cleanup of cleanups.splice(0)) cleanup();
    setDevtoolsActive(false);
  });

  it("includes every source's snapshot and events", async () => {
    setDevtoolsActive(true);
    cleanups.push(
      registerDevtoolsSource({
        id: 'capture-test-a',
        title: 'A',
        snapshot: () => ({ entries: 2 }),
      }),
      registerDevtoolsSource({ id: 'capture-test-b', title: 'B' })
    );
    devtoolsEvent('capture-test-a', 'first', { ms: 5 });
    devtoolsEvent('capture-test-b', 'second', undefined, 'warn');

    const capture = await buildCapture(createLocalClient(), [{ type: META }]);

    expect(capture.rrweb).toEqual([{ type: META }]);
    expect(capture.sources).toEqual([
      {
        id: 'capture-test-a',
        title: 'A',
        snapshot: { entries: 2 },
        events: [expect.objectContaining({ name: 'first', data: { ms: 5 } })],
      },
      {
        id: 'capture-test-b',
        title: 'B',
        snapshot: null,
        events: [expect.objectContaining({ name: 'second', level: 'warn' })],
      },
    ]);
    // What a saved file holds reads back as a capture.
    const saved: unknown = JSON.parse(JSON.stringify(capture));
    expect(captureFileSchema.parse(saved)).toEqual(saved);
  });

  it('keeps the other sources when one snapshot fails', async () => {
    cleanups.push(
      registerDevtoolsSource({
        id: 'capture-test-broken',
        title: 'Broken',
        snapshot: () => Promise.reject(new Error('no snapshot')),
      }),
      registerDevtoolsSource({
        id: 'capture-test-fine',
        title: 'Fine',
        snapshot: () => 'fine',
      })
    );

    const capture = await buildCapture(createLocalClient(), []);

    expect(capture.sources.map(({ id, snapshot }) => [id, snapshot])).toEqual([
      ['capture-test-broken', null],
      ['capture-test-fine', 'fine'],
    ]);
  });
});

describe('captureFileSchema', () => {
  it('rejects a file of another version', async () => {
    const capture = await buildCapture(createLocalClient(), []);

    expect(captureFileSchema.safeParse(capture).success).toBe(true);
    expect(
      captureFileSchema.safeParse({ ...capture, version: 2 }).success
    ).toBe(false);
  });
});

describe('createCaptureBuffer', () => {
  /** A checkout as rrweb emits it: a Meta event, a full snapshot, one change. */
  function checkout(
    buffer: ReturnType<typeof createCaptureBuffer>,
    at: number
  ) {
    buffer.add({ type: META, timestamp: at });
    buffer.add({ type: FULL_SNAPSHOT, timestamp: at });
    buffer.add({ type: INCREMENTAL, timestamp: at + 30_000 });
  }

  it('drops the oldest segment after the third checkout', () => {
    const buffer = createCaptureBuffer();
    // The first full snapshot, then two checkouts: three segments.
    for (const at of [0, 60_000, 120_000]) checkout(buffer, at);
    expect(buffer.stats()).toMatchObject({ events: 9, seconds: 150 });
    expect(buffer.events('recording').at(0)).toEqual({
      type: META,
      timestamp: 0,
    });

    checkout(buffer, 180_000);

    expect(buffer.stats()).toMatchObject({ events: 9, seconds: 150 });
    expect(buffer.events('recording').at(0)).toEqual({
      type: META,
      timestamp: 60_000,
    });
  });

  it('keeps the recording when stills start segments early', () => {
    const buffer = createCaptureBuffer();
    for (const at of [0, 60_000]) checkout(buffer, at);

    // Each still is a Meta event and a full snapshot of its own.
    for (const at of [100_000, 101_000, 102_000]) {
      buffer.add({ type: META, timestamp: at });
      buffer.add({ type: FULL_SNAPSHOT, timestamp: at });
    }

    expect(buffer.events('recording').at(0)).toEqual({
      type: META,
      timestamp: 0,
    });
    expect(buffer.stats().seconds).toBe(102);
  });

  it('gives the newest full snapshot alone as a still', () => {
    const buffer = createCaptureBuffer();
    // A change with no full snapshot before it cannot be replayed.
    buffer.add({ type: INCREMENTAL, timestamp: 0 });
    for (const at of [1000, 61_000]) checkout(buffer, at);

    expect(buffer.events('snapshot')).toEqual([
      { type: META, timestamp: 61_000 },
      { type: FULL_SNAPSHOT, timestamp: 61_000 },
    ]);
    expect(buffer.events('recording')).toHaveLength(6);
  });
});
