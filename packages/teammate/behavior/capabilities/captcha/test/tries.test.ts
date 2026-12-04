import { expect, test } from 'bun:test';
import { memoryDisk } from '../../../context/test/fakes.ts';
import { fileTries, pageOf } from '../tries.ts';

const file = 'run/captcha/tries.json';

/** Tries on one disk, read at `now` (changed by the test). */
const rig = () => {
  const disk = memoryDisk();
  const clock = { at: Temporal.Instant.from('2026-01-05T10:00:00Z') };
  const tries = fileTries({ disk, file, clock: { now: () => clock.at } });
  return { disk, clock, tries };
};

test('tries are counted per page in half an hour; older ones drop out', async () => {
  const { clock, tries } = rig();
  const signUp = pageOf('https://slack.com/get-started?step=2#top');
  expect(signUp).toBe('https://slack.com/get-started');
  await tries.record(signUp);
  clock.at = clock.at.add({ minutes: 20 });
  await tries.record(signUp);
  await tries.record('https://example.com/login');
  expect(await tries.count(signUp)).toBe(2);
  clock.at = clock.at.add({ minutes: 15 });
  expect(await tries.count(signUp)).toBe(1);
  expect(await tries.count('https://example.com/login')).toBe(1);
});

test("the owner's ask starts a page over with this try; a cleared check forgets it", async () => {
  const { tries } = rig();
  const page = 'https://slack.com/get-started';
  for (let index = 0; index < 3; index += 1) await tries.record(page);
  await tries.restart(page);
  expect(await tries.count(page)).toBe(1);
  await tries.clear(page);
  expect(await tries.count(page)).toBe(0);
});

test('a broken ledger is said by count, and the next write starts it over; a stray entry is skipped', async () => {
  const { disk, tries } = rig();
  const page = 'https://slack.com/get-started';
  await disk.write(file, 'not json');
  await expect(tries.count(page)).rejects.toThrow();
  await tries.record(page);
  expect(await tries.count(page)).toBe(1);
  await disk.write(
    file,
    JSON.stringify({ [page]: ['not a time', '2026-01-05T09:59:00Z'] })
  );
  expect(await tries.count(page)).toBe(1);
});

test('a page with no origin of its own, or no URL at all, is its own page', () => {
  expect(pageOf('about:blank')).toBe('about:blank');
  expect(pageOf('data:text/html,a')).toBe('data:text/html,a');
  expect(pageOf('not a url')).toBe('not a url');
});
