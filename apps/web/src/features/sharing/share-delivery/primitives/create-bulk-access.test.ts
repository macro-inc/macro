import { err, ok, type Result } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { expect, it, onTestFinished } from 'vitest';
import type { BulkAccessContext } from '../context/share-delivery-context';
import type {
  AccessChangeError,
  AccessItem,
  ItemAccessState,
} from '../core/bulk-access';
import type { ShareItemRef } from '../core/share-item';
import { createBulkAccess } from './create-bulk-access';

const WITH_CHANNEL: ItemAccessState = {
  t: 'loaded',
  access: {
    channels: new Map([['c1', 'view']]),
    people: new Map(),
    link: undefined,
    team: false,
  },
  refreshing: false,
};

const item = (id: string, state: ItemAccessState): AccessItem => ({
  kind: 'document',
  id,
  name: id,
  state,
});

it('reads an item it could not read again on Try again, so a later one can change it', async () => {
  const [items, setItems] = createSignal<readonly AccessItem[]>([
    item('a', WITH_CHANNEL),
    item('b', WITH_CHANNEL),
  ]);
  const applied: string[] = [];
  const reread: string[][] = [];
  let result: Result<void, AccessChangeError> = err({ kind: 'failed' });
  const context: BulkAccessContext = {
    apply: async (change) => {
      applied.push(change.item.id);
      return result;
    },
    refresh: async (refs: readonly ShareItemRef[]) => {
      reread.push(refs.map(({ id }) => id));
    },
  };
  const access = createRoot((dispose) => {
    onTestFinished(dispose);
    return createBulkAccess(items, context);
  });

  await access.run({
    t: 'remove',
    recipient: { t: 'channel', id: 'c1' },
    name: 'general',
  });
  // Reading b again failed, so Try again leaves it out but reads it again.
  setItems([item('a', WITH_CHANNEL), item('b', { t: 'failed' })]);
  result = ok(undefined);
  applied.length = 0;
  const outcome = await access.retry();

  expect(applied).toEqual(['a']);
  expect(reread.at(-1)).toEqual(['a', 'b']);
  expect(outcome?.failed.map(({ change }) => change.item.id)).toEqual(['b']);
});
