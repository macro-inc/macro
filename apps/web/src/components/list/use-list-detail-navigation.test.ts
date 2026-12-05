import { createRoot, createSignal } from 'solid-js';
import { afterEach, expect, it } from 'vitest';
import { useListDetailNavigation } from './use-list-detail-navigation';

type Row = { id: string };

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});

/**
 * A detail stepping through `ids` from `current`. Opening an id in `held`
 * is refused, as when another split already shows that item: the detail
 * stays where it is.
 */
function stepper(
  ids: string[],
  current: string,
  held: string[] = [],
  routing: string[] = []
) {
  const [rows, setIds] = createSignal(ids);
  const [currentId, setCurrentId] = createSignal(current);
  const opened: string[] = [];
  const navigation = createRoot((disposeRoot) => {
    dispose = disposeRoot;
    return useListDetailNavigation<Row, Row>({
      currentId,
      source: {
        items: () => rows().map((id) => ({ id })),
        hasMore: () => false,
        loadMore: async () => {},
        error: () => undefined,
      },
      getEntity: (row) => row,
      open: (row) => {
        opened.push(row.id);
        // A held item is refused; a routing one opens later, not yet.
        if (!held.includes(row.id) && !routing.includes(row.id))
          setCurrentId(row.id);
      },
      isHeldElsewhere: (row) => held.includes(row.id),
    });
  });
  const release = (id: string) => held.splice(held.indexOf(id), 1);
  return { navigation, opened, currentId, setCurrentId, setIds, release };
}

it('steps past an item another split shows on the next press the same way', async () => {
  const { navigation, opened, currentId } = stepper(['a', 'b', 'c', 'd'], 'a', [
    'b',
  ]);

  await navigation.navigate(1);
  expect(opened).toEqual(['b']);
  expect(currentId()).toBe('a');

  await navigation.navigate(1);
  expect(opened).toEqual(['b', 'c']);
  expect(currentId()).toBe('c');
});

it('steps the other way from the open item, not the one it could not open', async () => {
  const { navigation, opened, currentId } = stepper(
    ['a', 'b', 'c', 'd', 'e'],
    'c',
    ['d']
  );

  await navigation.navigate(1);
  await navigation.navigate(-1);

  expect(opened).toEqual(['d', 'b']);
  expect(currentId()).toBe('b');
});

it('forgets that step once an open goes through', async () => {
  const { navigation, opened, setCurrentId } = stepper(['a', 'b', 'c'], 'a');

  await navigation.navigate(1);
  // Back returns the detail to where the step started.
  setCurrentId('a');
  await navigation.navigate(1);

  expect(opened).toEqual(['b', 'b']);
});

it('has no next once the last item could not be opened', async () => {
  const { navigation } = stepper(['a', 'b', 'c'], 'b', ['c']);
  expect(navigation.canNext()).toBe(true);

  await navigation.navigate(1);

  expect(navigation.canNext()).toBe(false);
  expect(navigation.canPrevious()).toBe(true);
});

it.each([
  ['lifted to the top', ['b', 'z', 'a', 'c', 'd']],
  ['sunk to the end', ['z', 'a', 'c', 'd', 'b']],
])(
  'steps on from the open item when the one it could not open has %s',
  async (_move, moved) => {
    const { navigation, opened, setIds } = stepper(
      ['z', 'a', 'b', 'c', 'd'],
      'a',
      ['b']
    );

    await navigation.navigate(1);
    setIds(moved);
    await navigation.navigate(1);

    expect(opened).toEqual(['b', 'c']);
  }
);

it('steps past several items in a row that other splits show', async () => {
  const { navigation, opened, currentId } = stepper(
    ['a', 'b', 'c', 'd', 'e'],
    'a',
    ['b', 'c']
  );

  await navigation.navigate(1);
  await navigation.navigate(1);
  await navigation.navigate(1);

  expect(opened).toEqual(['b', 'c', 'd']);
  expect(currentId()).toBe('d');
});

it('reaches an item again once the other split lets it go', async () => {
  const { navigation, opened, currentId, release } = stepper(
    ['a', 'b', 'c'],
    'a',
    ['b']
  );

  await navigation.navigate(1);
  // The split that showed b closes.
  release('b');
  await navigation.navigate(1);

  expect(opened).toEqual(['b', 'b']);
  expect(currentId()).toBe('b');
});

it('goes on past an item still opening when pressed again quickly', async () => {
  const { navigation, opened } = stepper(['a', 'b', 'c'], 'a', [], ['b']);

  await navigation.navigate(1);
  await navigation.navigate(1);

  expect(opened).toEqual(['b', 'c']);
});

it('goes on past an item retried after its split let it go, while it opens', async () => {
  const { navigation, opened, release } = stepper(
    ['a', 'b', 'c'],
    'a',
    ['b'],
    ['b']
  );

  await navigation.navigate(1);
  release('b');
  await navigation.navigate(1);
  await navigation.navigate(1);

  expect(opened).toEqual(['b', 'b', 'c']);
});
