import { createRoot, createSignal } from 'solid-js';
import { expect, it } from 'vitest';
import type { CrmQuery } from '../context/crm-sources';
import { createRecordRead, refreshRecordWhenShown } from './record-refresh';

function record(data: unknown) {
  const state = { reads: 0 };
  const query: CrmQuery<unknown> = {
    data,
    isPending: false,
    isSuccess: data !== undefined,
    isLoading: false,
    isError: false,
    refetch: async () => {
      state.reads += 1;
    },
  };
  return { query, state };
}

function shownIn(initial: boolean, data: unknown) {
  const { query, state } = record(data);
  const [shown, setShown] = createSignal(initial);
  const dispose = createRoot((dispose) => {
    refreshRecordWhenShown(query, shown);
    return dispose;
  });
  return { state, setShown, dispose };
}

it('reads a cached record again when its view opens in the shown split', () => {
  const { state, dispose } = shownIn(true, { id: 'company-1' });
  expect(state.reads).toBe(1);
  dispose();
});

it('leaves a record with nothing cached to its first read', () => {
  const { state, dispose } = shownIn(true, undefined);
  expect(state.reads).toBe(0);
  dispose();
});

it('reads the record again each time its split comes forward, not while it stays forward or goes back', () => {
  const { state, setShown, dispose } = shownIn(false, { id: 'contact-1' });
  expect(state.reads).toBe(0);

  setShown(true);
  expect(state.reads).toBe(1);
  setShown(true);
  expect(state.reads).toBe(1);
  setShown(false);
  expect(state.reads).toBe(1);
  setShown(true);
  expect(state.reads).toBe(2);
  dispose();
});

it('reads a record once for lists that fail together, and again after', async () => {
  let finish: () => void = () => {};
  let reads = 0;
  const read = createRecordRead({
    data: { id: 'company-1' },
    isPending: false,
    isSuccess: true,
    isLoading: false,
    isError: false,
    refetch: () => {
      reads += 1;
      return new Promise<void>((resolve) => {
        finish = resolve;
      });
    },
  });
  read();
  read();
  expect(reads).toBe(1);
  finish();
  await Promise.resolve();
  await Promise.resolve();
  read();
  expect(reads).toBe(2);
});
