import { expect, test } from 'bun:test';
import { reportsOnline } from '../online.ts';

const settled = () => new Promise((resolve) => setTimeout(resolve, 20));

/**
 * A log that resolves `reported` once the server takes the report. Retries run
 * on timers, so a test waits for this instead of a fixed time, which a loaded
 * runner can outlast.
 */
const loggedUntilReported = () => {
  const entries: object[] = [];
  const { promise, resolve } = Promise.withResolvers<void>();
  return {
    entries,
    reported: promise,
    log: (entry: object) => {
      entries.push(entry);
      if ((entry as { online?: string }).online === 'reported') resolve();
    },
  };
};

test('reports once per run, however often presence reopens', async () => {
  const statuses: number[] = [];
  const online = reportsOnline({
    post: async () => {
      statuses.push(204);
      return 204;
    },
    log: () => {},
  });

  online.report();
  online.report();
  await settled();
  online.report();
  await settled();

  expect(statuses).toEqual([204]);
});

test('retries a failed report until the server takes it', async () => {
  const answers = [503, 0, 204];
  const sent: number[] = [];
  const log = loggedUntilReported();
  const online = reportsOnline({
    post: async () => {
      const status = answers.shift() ?? 204;
      sent.push(status);
      if (status === 0) throw new Error('connection reset');
      return status;
    },
    log: log.log,
    wait: 1,
  });

  online.report();
  await log.reported;

  expect(sent).toEqual([503, 0, 204]);
  expect(log.entries.at(-1)).toEqual({ online: 'reported', status: 204 });
});

test('keeps retrying a 404, for an auth service that has no route yet', async () => {
  // The agent's code can ship before the auth service that answers it.
  const answers = [404, 404, 204];
  const sent: number[] = [];
  const log = loggedUntilReported();
  const online = reportsOnline({
    post: async () => {
      const status = answers.shift() ?? 204;
      sent.push(status);
      return status;
    },
    log: log.log,
    wait: 1,
  });

  online.report();
  await log.reported;

  expect(sent).toEqual([404, 404, 204]);
});
