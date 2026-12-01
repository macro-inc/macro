import { expect, test } from 'bun:test';
import { requested } from '../../../events/sources/migrations.ts';
import { readManifest } from '../manifest.ts';
import type { Found } from '../scan.ts';

const manifest = (status: string, requestedAt: string): Found => {
  const read = readManifest(`---
number: 2
title: Rename a key
why: The runtime reads the new one.
touches: [config/screen.json]
ask_owner: true
reversible: true
status: ${status}
requested_at: ${requestedAt}
---
`);
  if (read.kind !== 'valid') throw new Error(read.error);
  return { ...read, folder: '02', path: '/agent/.migrations/02' };
};

/** Changes pushed by hand: each `change()` lets the source scan once more. */
const changes = () => {
  const waiting: (() => void)[] = [];
  const pending: number[] = [];
  return {
    iterable: {
      [Symbol.asyncIterator]: () => ({
        next: async (): Promise<IteratorResult<void>> => {
          if (pending.length > 0) pending.pop();
          else await new Promise<void>((resolve) => waiting.push(resolve));
          return { done: false, value: undefined };
        },
      }),
    },
    change: () => {
      const wake = waiting.shift();
      if (wake === undefined) pending.push(1);
      else wake();
    },
  };
};

test('a request is yielded once per requested_at, and an answered one never', async () => {
  // What each scan finds, in turn: the request, the same request again, the
  // request answered, and a reminder with a new requested_at.
  const scans = [
    [manifest('requested', '2026-12-02T10:00:00Z')],
    [manifest('requested', '2026-12-02T10:00:00Z')],
    [manifest('applied', '2026-12-02T10:00:00Z')],
    [manifest('requested', '2026-12-09T10:00:00Z')],
  ];
  let scanned = 0;
  const watched = changes();
  const stream = requested({
    scan: async () => scans[scanned++] ?? [],
    changes: watched.iterable,
  })[Symbol.asyncIterator]();

  expect((await stream.next()).value).toEqual({
    number: 2,
    title: 'Rename a key',
    why: 'The runtime reads the new one.',
    path: '/agent/.migrations/02',
    askOwner: true,
    touches: ['config/screen.json'],
  });
  expect(scanned).toBe(1);

  watched.change();
  watched.change();
  watched.change();
  expect((await stream.next()).value).toMatchObject({ number: 2 });
  expect(scanned).toBe(4);
});

test('a manifest the scan finds invalid is skipped', async () => {
  const watched = changes();
  const stream = requested({
    scan: async () => [
      {
        kind: 'invalid',
        folder: '01',
        path: '/agent/.migrations/01',
        error: 'no',
      },
      manifest('requested', '2026-12-02T10:00:00Z'),
    ],
    changes: watched.iterable,
  })[Symbol.asyncIterator]();
  expect((await stream.next()).value).toMatchObject({ number: 2 });
});
