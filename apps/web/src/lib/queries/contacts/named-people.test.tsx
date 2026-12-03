import { render } from '@solidjs/testing-library';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { type NamedPeople, useNamedPeople } from './named-people';

const directory = vi.hoisted(() => ({
  people: {} as Record<string, string[] | 'fail'>,
  asked: [] as string[],
  delayMs: 0,
}));
vi.mock('@service-storage/graphql-contacts', () => ({
  fetchContactNamedPeople: async ({ search }: { search: string }) => {
    directory.asked.push(search);
    if (directory.delayMs > 0)
      await new Promise((resolve) => setTimeout(resolve, directory.delayMs));
    const people = directory.people[search];
    if (people === 'fail') throw new Error('directory unavailable');
    return {
      user: {
        contactsNamedBy: (people ?? []).map((userId) => ({ userId })),
      },
    };
  },
}));

beforeEach(() => {
  vi.useFakeTimers();
  directory.people = {};
  directory.asked = [];
  directory.delayMs = 0;
});
afterEach(() => vi.useRealTimers());

function mount(
  names: Accessor<readonly string[]>,
  viewer: Accessor<string> = () => 'macro|viewer@example.com'
) {
  let people: NamedPeople | undefined;
  const Probe = () => {
    people = useNamedPeople(viewer, names);
    return null;
  };
  render(() => (
    <QueryClientProvider client={new QueryClient()}>
      <Probe />
    </QueryClientProvider>
  ));
  if (!people) throw new Error('not mounted');
  return people;
}

const settle = async () => {
  await vi.advanceTimersByTimeAsync(400);
};

it('answers each name once typing settles, and waits until then', async () => {
  directory.people = { pine: ['macro|Pine@example.com'] };
  const [names, setNames] = createSignal<readonly string[]>([]);
  const people = mount(names);

  setNames(['pine']);
  expect(people('pine'), 'not asked yet').toBeUndefined();
  await settle();
  expect(people('pine')).toEqual(['macro|pine@example.com']);
  expect(people('other'), 'not among the names').toEqual([]);
  expect(directory.asked).toEqual(['pine']);
});

it('keeps the answers it has while a new name is asked', async () => {
  directory.people = {
    pine: ['macro|pine@example.com'],
    bo: ['macro|bo@example.com'],
  };
  const [names, setNames] = createSignal<readonly string[]>(['pine']);
  const people = mount(names);
  await settle();

  setNames(['pine', 'bo']);
  expect(people('pine')).toEqual(['macro|pine@example.com']);
  expect(people('bo'), 'still being asked').toBeUndefined();
  await settle();
  expect(people('bo')).toEqual(['macro|bo@example.com']);
  expect(directory.asked, 'pine is read from its own cache').toEqual([
    'pine',
    'bo',
  ]);
});

it('names nobody for a name whose read failed, or one a prototype holds', async () => {
  directory.people = { zed: 'fail' };
  const [names] = createSignal<readonly string[]>(['zed', 'constructor']);
  const people = mount(names);
  await settle();
  expect(people('zed')).toEqual([]);
  expect(people('constructor')).toEqual([]);
});

it('never answers for one viewer with another viewer’s people', async () => {
  directory.people = { pine: ['macro|pine@example.com'] };
  const [viewer, setViewer] = createSignal('macro|viewer@example.com');
  const [names] = createSignal<readonly string[]>(['pine']);
  const people = mount(names, viewer);
  await settle();
  expect(people('pine')).toEqual(['macro|pine@example.com']);

  directory.people = { pine: ['macro|pinero@example.com'] };
  setViewer('macro|other@example.com');
  expect(people('pine'), 'the new viewer is still being asked').toBeUndefined();
  await settle();
  expect(people('pine')).toEqual(['macro|pinero@example.com']);
});

it('asks a name whose read failed again on reconnect, not minutes later', async () => {
  directory.people = { zed: 'fail' };
  const [names] = createSignal<readonly string[]>(['zed']);
  const people = mount(names);
  await settle();
  expect(people('zed')).toEqual([]);

  directory.people = { zed: ['macro|zed@example.com'] };
  onlineManager.setOnline(false);
  onlineManager.setOnline(true);
  await settle();
  expect(people('zed')).toEqual(['macro|zed@example.com']);
});

it('asks a failed name again when retried, as a repeated submit does', async () => {
  directory.people = { zed: 'fail' };
  const [names] = createSignal<readonly string[]>(['zed']);
  const people = mount(names);
  await settle();
  expect(people('zed')).toEqual([]);

  directory.people = { zed: ['macro|zed@example.com'] };
  directory.delayMs = 100;
  people.retryFailed();
  await vi.advanceTimersByTimeAsync(10);
  expect(people('zed'), 'being asked again, not nobody').toBeUndefined();
  await settle();
  expect(people('zed')).toEqual(['macro|zed@example.com']);
});
