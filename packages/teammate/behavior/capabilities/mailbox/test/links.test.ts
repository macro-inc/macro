import { expect, test } from 'bun:test';
import { withLinks } from '../arrivals.ts';
import { linkKey, linkKeys, linksIn } from '../links.ts';
import type { Arrival } from '../macro.ts';

test("a link's key is its host and path: the query and fragment don't matter, a front page has none", () => {
  const key = linkKey('https://Vendor.example/billing/confirm?t=1#x');
  expect(key).toHaveLength(32);
  expect(linkKey('https://vendor.example/billing/confirm/?t=2')).toBe(key);
  expect(linkKey('https://vendor.example/billing/other')).not.toBe(key);
  expect(linkKey('https://vendor.example/')).toBeUndefined();
  expect(linkKey('javascript:alert(1)')).toBeUndefined();
  expect(linkKey('not a url')).toBeUndefined();
});

test('the links in a text, each key once, without trailing punctuation', () => {
  const text =
    'Pay at https://vendor.example/pay?x=1. Or https://vendor.example/pay?x=2, and see (https://vendor.example/help).';
  expect(linksIn(text)).toEqual([
    'https://vendor.example/pay?x=1',
    'https://vendor.example/pay?x=2',
    'https://vendor.example/help',
  ]);
  expect(linkKeys(text)).toHaveLength(2);
});

const arrival = (
  messageId: string,
  risk: Arrival['injectionRisk']
): Arrival => ({
  messageId,
  receivedAt: '2026-12-03T10:00:00Z',
  injectionRisk: risk,
  expected: undefined,
  traceparent: undefined,
});

test("each arrival carries its mail's link keys; one that can't be read carries none, and high-risk mail isn't read", async () => {
  const read: string[] = [];
  const out: Arrival[] = [];
  const source = (async function* () {
    yield arrival('a', 'low');
    yield arrival('b', 'medium');
    yield arrival('c', 'high');
  })();
  for await (const each of withLinks(source, async (id) => {
    read.push(id);
    if (id === 'b') throw new Error('gone');
    return {
      untrusted: { subject: 'Hi', text: 'see https://vendor.example/pay' },
    };
  }))
    out.push(each);
  expect(read).toEqual(['a', 'b']);
  expect(out[0]?.links).toEqual([linkKey('https://vendor.example/pay') ?? '']);
  expect(out[1]?.links).toEqual([]);
  expect(out[2]?.links).toBeUndefined();
});

test('a read that hangs gives up, and the mail after it still comes', async () => {
  const failed: string[] = [];
  const out: Arrival[] = [];
  const source = (async function* () {
    yield arrival('stuck', 'low');
    yield arrival('next', 'low');
  })();
  for await (const each of withLinks(
    source,
    (id) =>
      id === 'stuck'
        ? new Promise(() => undefined)
        : Promise.resolve({ untrusted: { subject: '', text: '' } }),
    { timeoutMs: 10, failed: (id) => failed.push(id) }
  ))
    out.push(each);
  expect(out.map(({ messageId, links }) => [messageId, links?.length])).toEqual(
    [
      ['stuck', 0],
      ['next', 0],
    ]
  );
  expect(failed).toEqual(['stuck']);
});
