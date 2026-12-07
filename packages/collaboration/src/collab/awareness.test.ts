import { createRoot } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createAwareness, type SelectionCodec } from './awareness';

const CODEC: SelectionCodec<{ at: number }, { at: number }> = {
  encode: (selection) => selection,
  decode: (encoded) => encoded,
};

const flushStore = async () => {
  // The store reports changes in a microtask; the signal updates after it.
  for (let i = 0; i < 3; i += 1) await Promise.resolve();
};

describe('createAwareness', () => {
  it('clearing the local selection clears the local signal, keeping the user', async () => {
    await createRoot(async (dispose) => {
      const awareness = createAwareness('1', 'user-1', CODEC);
      awareness.updateLocalAwareness({ at: 3 });
      await flushStore();
      expect(awareness.local().selection).toEqual({ at: 3 });

      awareness.updateLocalAwareness(undefined);
      await flushStore();
      expect(awareness.local().selection).toBeUndefined();
      expect(awareness.local().user.userId).toBe('user-1');

      // Restoring re-encodes with the kept user.
      awareness.updateLocalAwareness({ at: 5 });
      await flushStore();
      expect(awareness.local()).toMatchObject({
        user: { userId: 'user-1' },
        selection: { at: 5 },
      });
      dispose();
    });
  });
});
