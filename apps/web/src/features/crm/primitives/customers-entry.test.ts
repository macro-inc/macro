import { createEffect, createRoot, createSignal } from 'solid-js';
import { expect, it, onTestFinished } from 'vitest';
import { createCustomersEntry } from './customers-entry';

it('reads pipelines only without CRM access and keeps Customers while one is shared', () => {
  const [allowed, setAllowed] = createSignal(true);
  const [shared, setShared] = createSignal(true);
  const asked: string[] = [];
  const customers = createRoot((dispose) => {
    onTestFinished(dispose);
    return createCustomersEntry({
      allowed,
      teamId: () => 'team',
      // Like a query, it reads the team as soon as it is created and on every change.
      hasPipelines: (teamId) => {
        createEffect(() => {
          const team = teamId();
          if (team) asked.push(team);
        });
        return () => teamId() !== undefined && shared();
      },
    });
  });
  expect(customers()).toBe(true);
  expect(asked).toEqual([]);

  setAllowed(false);
  expect(asked).toEqual(['team']);
  expect(customers()).toBe(true);
  setShared(false);
  expect(customers()).toBe(false);

  setAllowed(true);
  expect(customers()).toBe(true);
  expect(asked).toEqual(['team']);
});
