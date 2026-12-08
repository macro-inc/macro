import { AI_USAGE_LIMIT_ERROR } from '@app/lib/service-clients/ai-usage-limit';
import { throwOnErr } from '@core/util/result';
import { scheduledActionClient } from '@service-scheduled-action/client';
import { ResultAsync } from 'neverthrow';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { getErrorMessage } from '../core/routine-draft';
import { runRefusalMessage } from './run-refusal';

const fetch = vi.fn<typeof window.fetch>();

beforeEach(() => {
  fetch.mockReset();
  vi.stubGlobal('fetch', fetch);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

/** What the run's toast says when starting it fails with `response`. */
async function toastText(response: Response): Promise<string> {
  fetch.mockResolvedValueOnce(response);
  const run = await ResultAsync.fromPromise(
    throwOnErr(() => scheduledActionClient.runNow({ scheduleId: 'schedule' })),
    (thrown) => thrown
  );
  const error = run._unsafeUnwrapErr();
  return runRefusalMessage(error) ?? getErrorMessage(error);
}

function refusal(code: string, apps: string[]): Response {
  return Response.json(
    { code, apps, error: 'Server explanation' },
    { status: 422 }
  );
}

test('a run refused for a disconnected app says which to connect and where', async () => {
  expect(await toastText(refusal('apps_not_connected', ['GitHub']))).toBe(
    "This routine needs GitHub connected. Connect it under Connections on the routine's page, then run it again."
  );
  expect(
    await toastText(refusal('apps_not_connected', ['GitHub', 'Linear']))
  ).toBe(
    "This routine needs GitHub and Linear connected. Under Connections on the routine's page, connect any that aren't, then run it again."
  );
});

test("a run refused because its agent can't use apps says so and names them", async () => {
  expect(
    await toastText(refusal('apps_unsupported', ['GitHub', 'Linear', 'Slack']))
  ).toBe(
    "The agent this routine runs on can't use apps. Remove GitHub, Linear, and Slack from the routine or pick another agent, then run it again."
  );
});

test("a refusal naming no app, or one this client doesn't know, shows the server's words", async () => {
  expect(await toastText(refusal('apps_not_connected', []))).toBe(
    'Server explanation'
  );
  expect(await toastText(refusal('apps_on_fire', ['GitHub']))).toBe(
    'Server explanation'
  );
});

test('other refusals keep their own messages', async () => {
  expect(
    await toastText(new Response('invalid routine task', { status: 422 }))
  ).toBe('HTTP error! status: 422');
  fetch.mockResolvedValueOnce(
    Response.json(
      { code: 'ai_allowance_exhausted', error: 'Usage blocked' },
      { status: 402 }
    )
  );
  const result = await scheduledActionClient.runNow({ scheduleId: 'schedule' });
  expect(result._unsafeUnwrapErr()).toEqual([
    {
      code: AI_USAGE_LIMIT_ERROR,
      reason: 'ai_allowance_exhausted',
      message: 'Usage blocked',
    },
  ]);
});

test('a run refused because it would loop or pass a chain limit says why, not a generic failure', async () => {
  const chain = (code: string, reason: string) =>
    Response.json(
      { code, reason, path: ['routine-a'], error: 'Server explanation' },
      { status: 409 }
    );
  expect(await toastText(chain('cascade_cycle', 'cycle'))).toBe(
    'Not started: this routine is already part of the chain of routines that started this run.'
  );
  expect(await toastText(chain('cascade_limit', 'fan_out'))).toBe(
    'Not started: this run has already started as many runs as one run can.'
  );
  expect(await toastText(chain('cascade_limit', 'newer_limit'))).toBe(
    'Server explanation'
  );
  // A plain-text 409 (already running) is not a chain refusal.
  expect(
    await toastText(new Response('already running', { status: 409 }))
  ).toBe('Resource conflict');
});
