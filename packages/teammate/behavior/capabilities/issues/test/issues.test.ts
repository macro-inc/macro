import { expect, test } from 'bun:test';
import { invoke } from '../../../../test/invoke.ts';
import { issuesModule, reportIssue } from '../index.ts';
import type { IssuePorts } from '../wire.ts';

/** Ports whose harness answers `answer` (a status and body), keeping what was sent, logged and told. */
const rig = (answer: { readonly status: number; readonly body: object }) => {
  const sent: {
    body: unknown;
    wake: string | null;
    traceparent: string | null;
  }[] = [];
  const logged: object[] = [];
  const told: string[] = [];
  const issues: IssuePorts = {
    relay: async () => ({ url: 'http://relay/', token: 'relay-token' }),
    fetch: async (request) => {
      expect(request.url).toBe('http://relay/brain/teammate/issue-reports');
      sent.push({
        body: await request.json(),
        wake: request.headers.get('x-macro-agent-session-id'),
        traceparent: request.headers.get('traceparent'),
      });
      return Response.json(answer.body, { status: answer.status });
    },
    trace: (_name, run) =>
      run({
        set: () => undefined,
        traceparent: () =>
          '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01',
      }),
    timeoutMs: 1_000,
    log: {
      event: async (_stream, entry) => {
        logged.push(entry);
      },
    },
    wakeId: () => '0193a000-0000-7000-8000-0000000000aa',
    id: () => '0193a000-0000-7000-8000-000000000003',
    runtimeVersion: () => '3.0.0/image',
    tellOwner: async (text) => {
      told.push(text);
      return 'sent';
    },
  };
  return { context: { issues }, sent, logged, told };
};

// Split so no secret scanner sees a whole token here.
const token = `xox${'b-1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv'}`;

test("a report goes to Macro's engineers masked, in the wake's trace, and the owner hears it was posted", async () => {
  const { context, sent, told } = rig({
    status: 200,
    body: { outcome: 'posted' },
  });

  const filed = await reportIssue(context, {
    summary: `Slack refused my token ${token}`,
    category: 'macroServiceError',
    whatIWasDoing: 'Posting a channel summary',
    whatITried: 'Retried with password: hunter2-Secret9 twice',
    capability: 'chat.send',
  });

  expect(filed).toEqual({ outcome: 'posted' });
  expect(sent).toEqual([
    {
      wake: '0193a000-0000-7000-8000-0000000000aa',
      traceparent: '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01',
      body: {
        id: '0193a000-0000-7000-8000-000000000003',
        category: 'macroServiceError',
        summary: 'Slack refused my token xoxb-…[redacted 44 chars]',
        whatIWasDoing: 'Posting a channel summary',
        whatITried: 'Retried with password: …[redacted 15 chars] twice',
        capability: 'chat.send',
        traceId: '4bf92f3577b34da6a3ce929d0e0e4736',
        runtimeVersion: '3.0.0/image',
      },
    },
  ]);
  expect(told).toEqual([
    "I reported a problem with Macro to Macro's engineers: Slack refused my token xoxb-…[redacted 44 chars]",
  ]);
});

test('a repeat is counted without telling the owner again; a refusal is logged and answered, never thrown', async () => {
  const repeated = rig({
    status: 200,
    body: { outcome: 'repeated', reports: 2 },
  });
  const issue = {
    summary: 'The tasks API answered 502',
    category: 'macroServiceError',
    whatIWasDoing: 'Updating my task',
    whatITried: 'Tried again a minute later',
  } as const;
  expect(await reportIssue(repeated.context, issue)).toEqual({
    outcome: 'repeated',
    reports: 2,
  });
  expect(repeated.told).toEqual([]);

  const refused = rig({
    status: 400,
    body: { code: 'invalid_input', message: 'capability is 1 to 80 letters' },
  });
  expect(await reportIssue(refused.context, issue)).toEqual({
    outcome: 'refused',
    status: 400,
    reason: 'capability is 1 to 80 letters',
  });
  expect(refused.logged).toEqual([
    {
      report_issue: 'agent',
      id: '0193a000-0000-7000-8000-000000000003',
      category: 'macroServiceError',
      outcome: 'refused',
      status: 400,
      reason: 'capability is 1 to 80 letters',
    },
  ]);
  expect(refused.told).toEqual([]);
});

test('a report out of bounds, or of a category that does not exist, never reaches Macro', async () => {
  const { context, sent } = rig({ status: 200, body: { outcome: 'posted' } });
  await expect(
    reportIssue(context, {
      summary: ' ',
      category: 'permissionDenied',
      whatIWasDoing: 'x',
      whatITried: 'y',
    })
  ).rejects.toThrow('summary is 1 to 300 characters');
  expect(
    (
      await invoke(issuesModule, 'reportIssue', context, {
        summary: 'x',
        category: 'everythingIsOnFire',
        whatIWasDoing: 'x',
        whatITried: 'y',
      })
    ).kind
  ).toBe('invalid');
  expect(sent).toEqual([]);
});
