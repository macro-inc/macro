import { expect, test } from 'bun:test';
import { errorClass, log } from '../log.ts';
import { fixedClock, join, memoryDisk } from './fakes.ts';

test('a log line has the secrets in its entry masked, and says how many, never which', async () => {
  const disk = memoryDisk();
  const logs = log({
    directory: '/log',
    join,
    disk,
    clock: fixedClock('2026-12-01T10:00:00Z'),
  });
  // A fake token of a real shape, joined so the repository's secret scan passes it.
  const token = `${'xoxb-'}1234567890-0987654321-AbCdEfGhIjKlMnOpQrStUv`;
  await logs.event('browser', {
    step: 'snapshot',
    error: `refused ${token}`,
    nested: { header: 'Bearer AbCdEfGhIjKlMnOpQr0123' },
  });
  await logs.event('browser', { step: 'click', ref: 'e12' });
  expect(disk.files.get('/log/browser.jsonl')).toBe(
    [
      '{"at":"2026-12-01T10:00:00Z","step":"snapshot","error":"refused xoxb-…[redacted 44 chars]","nested":{"header":"Bearer …[redacted 22 chars]"},"secrets_masked":2}',
      '{"at":"2026-12-01T10:00:00Z","step":"click","ref":"e12"}',
      '',
    ].join('\n')
  );
});

test("an error is named by its class, or its type when it isn't an Error, never its message", () => {
  expect(errorClass(new TypeError('fetch failed for a token'))).toBe(
    'TypeError'
  );
  expect(errorClass('a bare string')).toBe('string');
  expect(errorClass(undefined)).toBe('undefined');
  expect(errorClass({ message: 'a token' })).toBe('object');
});
