import { describe, expect, it } from 'vitest';
import { createPageWrites } from './live-attention-feed';

/** A page read as the normalized cache shows it, with its write pending. */
function pageRead(key: number) {
  let store = () => {};
  const persistence = new Promise<string>((resolve) => {
    store = () => resolve('revision');
  });
  const result = {
    operation: { key },
    data: {},
    extensions: {
      __macroNormalizedCache: { source: 'live-network', persistence },
    },
  } as unknown as Parameters<ReturnType<typeof createPageWrites>['observe']>[0];
  return { result, store };
}

describe('createPageWrites', () => {
  it('waits for a page read shown while it waits, too', async () => {
    const writes = createPageWrites();
    const first = pageRead(1);
    writes.observe(first.result);
    let answer: boolean | undefined;
    const waiting = (async () => {
      answer = await writes.stored();
    })();

    // The next page loads while the first is being stored.
    const second = pageRead(2);
    writes.observe(second.result);
    first.store();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(answer).toBeUndefined();

    second.store();
    await waiting;
    expect(answer).toBe(true);
  });
});
