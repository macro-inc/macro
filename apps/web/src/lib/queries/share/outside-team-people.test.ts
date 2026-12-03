import { render, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { createComponent } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { sharePermissionKeys } from './keys';

const getOutsideTeamPeople = vi.hoisted(() => vi.fn());

vi.mock('@service-storage/client', () => ({
  storageServiceClient: { getOutsideTeamPeople },
}));

import { useOutsideTeamPeople } from './outside-team-people';

const TASK = { entityType: 'document' as const, id: 'task-id' };
const OLD = 'macro|old@example.com';
const NEW = 'macro|new@example.com';

function mount(cachedAgo: number) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  client.setQueryData(
    sharePermissionKeys.outsideTeamPeople(TASK.entityType, TASK.id).queryKey,
    [OLD],
    { updatedAt: Date.now() - cachedAgo }
  );
  let people!: ReturnType<typeof useOutsideTeamPeople>;
  render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        people = useOutsideTeamPeople(() => TASK);
        return null;
      },
    })
  );
  return { client, people };
}

afterEach(() => {
  getOutsideTeamPeople.mockReset();
});

it('counts a fresh answer as current, and an older one only once the refetch on mount lands', async () => {
  const fresh = mount(0);
  expect(fresh.people.ids()).toEqual([OLD]);
  expect(fresh.people.current()).toBe(true);
  fresh.client.clear();

  getOutsideTeamPeople.mockResolvedValue(ok({ user_ids: [NEW, OLD] }));
  const stale = mount(60_000);
  expect(stale.people.ids()).toEqual([OLD]);
  expect(stale.people.current()).toBe(false);
  await waitFor(() => expect(stale.people.current()).toBe(true));
  expect(stale.people.ids()).toEqual([NEW, OLD]);
  stale.client.clear();
});

it('keeps showing an older answer whose refetch failed without counting it as current', async () => {
  getOutsideTeamPeople.mockResolvedValue(
    err([{ code: 'INTERNAL', message: 'unavailable' }])
  );
  const { client, people } = mount(60_000);
  await waitFor(() =>
    expect(
      client.getQueryState(
        sharePermissionKeys.outsideTeamPeople(TASK.entityType, TASK.id).queryKey
      )?.status
    ).toBe('error')
  );
  expect(people.ids()).toEqual([OLD]);
  expect(people.current()).toBe(false);

  getOutsideTeamPeople.mockResolvedValue(ok({ user_ids: [NEW] }));
  await client.refetchQueries();
  await waitFor(() => expect(people.current()).toBe(true));
  expect(people.ids()).toEqual([NEW]);
  client.clear();
});
