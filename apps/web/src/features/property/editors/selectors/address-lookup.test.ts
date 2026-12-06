import { render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { createComponent, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const getUserNames = vi.hoisted(() => vi.fn());

vi.mock('@service-auth/client', () => ({
  authServiceClient: { getUserNames },
}));

import { createAddressLookup } from './address-lookup';

const ADDRESS = 'sam@example.com';

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  getUserNames.mockReset();
});

it('looks an address up 250 ms after it was typed, however the listed people change meanwhile', async () => {
  getUserNames.mockResolvedValue(
    ok({
      names: [{ id: `macro|${ADDRESS}`, first_name: 'Sam', last_name: 'Lee' }],
    })
  );
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const [text, setText] = createSignal('');
  const [team, setTeam] = createSignal(['ana@example.com']);
  let lookup!: ReturnType<typeof createAddressLookup>;
  const Picker = () => {
    lookup = createAddressLookup({
      enabled: () => true,
      text,
      listed: (address) => team().includes(address),
    });
    return null;
  };
  render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        return createComponent(Picker, {});
      },
    })
  );

  setText(ADDRESS);
  await vi.advanceTimersByTimeAsync(200);
  setTeam(['ana@example.com', 'bo@example.com']);
  expect(lookup()).toEqual({ t: 'pending', address: ADDRESS });

  await vi.advanceTimersByTimeAsync(60);
  expect(lookup()).toEqual({
    t: 'account',
    user: { id: `macro|${ADDRESS}`, email: ADDRESS, name: 'Sam Lee' },
  });
  client.clear();
});
