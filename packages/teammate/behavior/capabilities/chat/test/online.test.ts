import { expect, test } from 'bun:test';
import { reportsOnline } from '../online.ts';

/** A log that also resolves once the report is taken: the test waits on that, not on a clock. */
const logged = () => {
  const entries: object[] = [];
  const reported = Promise.withResolvers<void>();
  return {
    entries,
    reported: reported.promise,
    log: (entry: object) => {
      entries.push(entry);
      if ('online' in entry && entry.online === 'reported') reported.resolve();
    },
  };
};

test('reports once per run, however often presence reopens', async () => {
  const statuses: number[] = [];
  const { log, reported } = logged();
  const online = reportsOnline({
    post: async () => {
      statuses.push(204);
      return 204;
    },
    log,
  });

  online.report();
  online.report();
  await reported;
  // A report starts its request at once, so one made now would be seen.
  online.report();

  expect(statuses).toEqual([204]);
});

test('retries a failed report until the server takes it', async () => {
  const answers = [503, 0, 204];
  const sent: number[] = [];
  const { log, reported, entries } = logged();
  const online = reportsOnline({
    post: async () => {
      const status = answers.shift() ?? 204;
      sent.push(status);
      if (status === 0) throw new Error('connection reset');
      return status;
    },
    log,
    wait: 1,
  });

  online.report();
  await reported;

  expect(sent).toEqual([503, 0, 204]);
  expect(entries.at(-1)).toEqual({ online: 'reported', status: 204 });
});

test('keeps retrying a 404, for an auth service that has no route yet', async () => {
  // The agent's code can ship before the auth service that answers it.
  const answers = [404, 404, 204];
  const sent: number[] = [];
  const { log, reported } = logged();
  const online = reportsOnline({
    post: async () => {
      const status = answers.shift() ?? 204;
      sent.push(status);
      return status;
    },
    log,
    wait: 1,
  });

  online.report();
  await reported;

  expect(sent).toEqual([404, 404, 204]);
});
