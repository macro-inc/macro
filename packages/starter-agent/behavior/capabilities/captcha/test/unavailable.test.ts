/**
 * solveCaptcha when the harness can't solve (no solver key): it hands the
 * check to a person at once, starts no solver and tries nothing again.
 */
import { afterAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { passthrough } from '../../../agent/claude.ts';
import type { Shell } from '../../../context/shell.ts';
import { driverPorts } from '../../browser/driver.ts';
import { solveCaptcha } from '../index.ts';
import { recaptchaTestKey, startFixture } from './fixture.ts';

const fixture = startFixture({
  run: () => ({ outcome: 'notConfigured' }),
  solve: () => {
    throw new Error('nothing is solved when solving is unavailable');
  },
});
afterAll(() => fixture.stop());

test('unavailable solving hands the check to a person, with no solver started and no retry', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'captcha-unavailable-'));
  const advisory = join(directory, 'screen-driver');
  const driving = driverPorts({
    advisory,
    lease: join(directory, 'run', 'solver-lease.json'),
    now: () => Date.now(),
  });
  let solverRuns = 0;
  const shell: Shell = {
    run: () => {
      solverRuns += 1;
      return Promise.resolve({ code: 0, stdout: '', stderr: '' });
    },
    start: () => {
      throw new Error('nothing starts in the background');
    },
    alive: () => false,
  };

  const answer = await solveCaptcha(
    {
      captcha: {
        config: {
          runs: join(directory, 'runs'),
          harnessIdFile: join(directory, 'harness-id'),
          server: join(import.meta.dir, '..', 'mcp.ts'),
          runLimitMs: 1_000,
        },
        browserEndpoint: 'http://127.0.0.1:1',
        screenDriver: advisory,
        withPage: <Value>() =>
          Promise.resolve({
            targetId: 'tab-1',
            url: `${fixture.origin}/recaptcha`,
            pageUrl: `${fixture.origin}/recaptcha`,
            challenge: {
              kind: 'recaptchaV2',
              siteKey: recaptchaTestKey,
              invisible: false,
              enterprise: false,
            },
          } as Value),
        driving,
        fetch: (request) => fetch(request),
      },
      config: { me: 'agent-1@example.invalid' },
      shell,
      sandbox: [],
      join,
      relay: () =>
        Promise.resolve({ url: fixture.origin, token: 'relay-capability' }),
      macro: () => Promise.reject(new Error('no web app in this test')),
      trace: passthrough,
    },
    { reason: 'signing in to the shop' }
  );

  expect(answer).toEqual({
    outcome: 'notConfigured',
    next: "Automatic solving of human checks is not available here. Stop working on this page and don't call solveCaptcha again for it. Tell your owner the website wants a human check that a person has to complete in your browser: they, or a team owner or admin if they can't, can Take over your screen (send them the screen link if there is one), complete it, then Hand back. Carry on once they hand it back.",
  });
  expect(answer.next).not.toMatch(/sign.?in|log.?in|access|permission/i);
  expect(fixture.seen.map(({ path }) => path)).toEqual(['/brain/captcha/runs']);
  expect(solverRuns).toBe(0);
  expect(await driving.driver()).toEqual({ kind: 'agent' });
  await rm(directory, { recursive: true, force: true });
});
