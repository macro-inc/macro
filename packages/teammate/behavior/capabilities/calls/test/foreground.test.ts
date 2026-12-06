import { expect, test } from 'bun:test';
import { created, type Digest, type Report } from '../../jobs/digest.ts';
import { progress, type Watched } from '../foreground.ts';

const now = Temporal.Instant.from('2026-12-04T10:00:00Z');
const job = created({
  id: 'job-1',
  label: 'Draw the frog',
  request: 'Wolf asked: draw the frog.',
  now,
});
const report = (
  kind: Report['kind'],
  text: string,
  outcome?: 'done' | 'failed'
): Report => ({
  kind,
  text,
  ...(outcome === undefined ? {} : { outcome }),
  at: now.toString(),
  delivery: { status: 'none' },
});
const watched: Watched = {
  id: 'job-1',
  label: 'Draw the frog',
  said: 0,
  over: false,
};

test("a job's updates are said once each, and its end once, then it's no longer watched", () => {
  const running: Digest = {
    ...job,
    status: 'running',
    reports: [report('milestone', 'Opened Excalidraw.')],
  };
  const first = progress(watched, running);
  expect(first.say).toEqual(['On Draw the frog: Opened Excalidraw.']);
  expect(progress(first.next, running).say).toEqual([]);

  const done: Digest = {
    ...running,
    status: 'done',
    reports: [
      ...running.reports,
      report('final', 'The frog is in the shared canvas.', 'done'),
    ],
  };
  const last = progress(first.next, done);
  expect(last.say).toEqual([
    'Draw the frog is done. The frog is in the shared canvas.',
  ]);
  expect(last.next.over).toBe(true);
  expect(progress(last.next, done).say).toEqual([]);
});

test('a stopped job is said stopped, a failed one says why, and a long result is cut', () => {
  expect(progress(watched, { ...job, status: 'cancelled' }).say).toEqual([
    'Stopped Draw the frog.',
  ]);
  expect(
    progress(watched, {
      ...job,
      status: 'failed',
      reports: [report('final', 'The site was down.', 'failed')],
    }).say
  ).toEqual(["Draw the frog didn't work out. The site was down."]);
  const [long] = progress(watched, {
    ...job,
    status: 'done',
    reports: [report('final', 'x'.repeat(1000), 'done')],
  }).say;
  expect(long?.length).toBeLessThanOrEqual(430);
  expect(progress(watched, undefined).say).toEqual([]);
});
